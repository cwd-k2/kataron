//! Summarize a value in terms of an unchanged positional input. Paths contain
//! no syntax nodes, caller types or local identities, so they can be composed
//! across files and instantiated independently at each call.
use super::*;
use index::{Instance, Operation, Projection, Step};

use index::results::LIMIT;

// An earlier list producer can shift the guarded slot even when its
// scalar type looks precise. A later expression can write an aliased slot
// before Perl copies @_. Only use an unambiguous, stable argument.
fn guard_argument<'a, 's>(
    call: Call<'_, '_>,
    args: &'a [(Expr<'s>, Ty)],
    index: usize,
) -> Option<&'a (Expr<'s>, Ty)> {
    let actual = args.get(index)?;
    let offset = usize::from(call.kind == Kind::Method);
    let literal = |arg: Expr<'_>| {
        matches!(
            arg.kind(),
            "number" | "undef_expression" | "boolean" | "boolean_literal"
        ) || crate::extension::literal(arg).is_some()
    };
    if args.len() != call.nodes.len() + offset
        || !call.nodes.iter().enumerate().all(|(i, arg)| {
            literal(*arg)
                || i + offset <= index
                    && matches!(
                        arg.kind(),
                        "scalar"
                            | "anonymous_array_expression"
                            | "anonymous_hash_expression"
                            | "string_literal"
                            | "interpolated_string_literal"
                    )
        })
    {
        return None;
    }
    Some(actual)
}

pub(super) struct Value {
    ty: Ty,
    class: Option<String>,
}
impl Value {
    fn plain(ty: Ty) -> Self {
        let class = if let Named(cls) | Object(cls) = &ty {
            Some(cls.clone())
        } else {
            None
        };
        Self { ty, class }
    }
    fn scalar(self) -> Self {
        let mut value = Self::plain(lists::scalar_projection(self.ty));
        value.class = self.class.or(value.class);
        value
    }
    fn field(&self, key: &str) -> Option<Self> {
        let ty = match &self.ty {
            Record(fields) | Open(fields, _) => {
                let (ty, optional) = fields.get(key)?;
                if *optional {
                    ty.clone().nullable()
                } else {
                    ty.clone()
                }
            }
            Hash(t) => (**t).clone().nullable(),
            _ => return None,
        };
        Some(Self::plain(ty))
    }
}

impl Check<'_> {
    pub(in crate::check) fn remember_projection(&mut self, site: Expr<'_>, path: Projection) {
        let span = site.span();
        self.body
            .values
            .projections
            .insert((span.start, span.end), path);
    }

    pub(in crate::check) fn projection(&self, site: Expr<'_>) -> Option<Projection> {
        if self.body.routine.is_empty() {
            return None;
        }
        if let Some(input) = self.input_position(site) {
            return Some(Projection {
                input,
                steps: vec![],
                scalar: false,
            });
        }
        let span = match site.kind() {
            "scalar" => {
                let slot = self.env.get(&self.program.binding(site))?;
                if self.body.flow.stores.contains(&slot.def.start)
                    || self.body.flow.writes.contains(&slot.def.start)
                {
                    return None;
                }
                slot.def.clone()
            }
            "parenthesized_expression" if site.list().len() == 1 => {
                return self.projection(site.first()?);
            }
            "hash_element_expression" | "array_element_expression" => {
                let base = site.first()?;
                if base.kind() == "container_variable" {
                    return None;
                }

                let mut path = self.projection(base)?;
                if !path.can_extend() {
                    return None;
                }
                path.scalar = false;
                path.steps.push(if let Some(key) = site.field("key") {
                    Step::Field(self.field_key(key)?.into())
                } else {
                    Step::Index(aggregate::decimal_offset(site.get("index"))?)
                });
                return Some(path);
            }
            _ => site.span(),
        };
        self.body
            .values
            .projections
            .get(&(span.start, span.end))
            .cloned()
    }
    pub(super) fn open_projection(&self, site: Expr<'_>, ty: &Ty) -> Option<Projection> {
        if *ty != Unknown {
            return None;
        }
        self.projection(site).filter(|p| {
            p.can_extend()
                && (!p.steps.is_empty()
                    || self
                        .body
                        .params
                        .classes
                        .get(p.input)
                        .is_none_or(String::is_empty))
        })
    }

    pub(super) fn project(&mut self, site: Expr<'_>, ty: &Ty, path: &Projection) -> Option<Value> {
        let value = Value {
            ty: ty.clone(),
            class: self.receiver(site, ty),
        };
        self.follow(value, path, 0, self.field_owner(site))
    }

    fn follow(
        &mut self,
        mut value: Value,
        path: &Projection,
        depth: usize,
        owner: Option<usize>,
    ) -> Option<Value> {
        if depth + path.steps.len() > LIMIT {
            return None;
        }
        for (i, step) in path.steps.iter().enumerate() {
            value = value.scalar();
            value = match step {
                Step::Field(key) => value
                    .field(key)
                    .or_else(|| {
                        let id = owner.filter(|_| i == 0)?;
                        let ty = self.body.flow.facts.fields.get(&(id, key.clone()))?;
                        Some(Value::plain(ty.clone()))
                    })
                    .or_else(|| {
                        let name = self.interface_field(value.class.as_deref()?, key)?;
                        Some(Value::plain(Object(name.clone())))
                    })?,
                Step::Index(i) if matches!(value.ty, Array(_) | TupleRef(_)) => {
                    Value::plain(aggregate::array_slot(value.ty, &i.to_string(), false))
                }
                Step::Index(_) => return None,
                Step::Call(c) => self.operation(value, c, None, depth + i + 1)?,
            };
        }
        Some(if path.scalar { value.scalar() } else { value })
    }

    // Validation and result projection use exactly the same lookup and
    // arity checks. Only the validation pass owns argument diagnostics.
    pub(super) fn operation(
        &mut self,
        value: Value,
        op: &Operation,
        validate: Option<Expr<'_>>,
        depth: usize,
    ) -> Option<Value> {
        let value = value.scalar();
        let argc = op.arguments.len();
        let Some(method) = &op.method else {
            let Fn(sig) = value.ty else { return None };
            if !sig.implicit_args && sig.args.len() != argc {
                return None;
            }
            if let Some(site) = validate {
                self.check_member_args(site, op, &sig.args)
            }
            return Some(Value::plain(instantiate(&sig, None, op)));
        };
        let class = value.class.as_deref()?;
        let api = self
            .api_method(class, method)
            .filter(|a| a.accepts_count(argc));
        let Some(f) = self.hierarchy.resolve(&self.idx, class, method) else {
            let spec = api?;
            return Some(Value {
                ty: spec.value(Some(class), argc, op.arguments.first().map(|k| k.ty())),
                class: spec.class(class),
            });
        };
        if argc + 1 < f.minimum || !f.variadic && argc >= f.sig.args.len() {
            return None;
        }
        if f.annotated
            && let Some(site) = validate
        {
            self.check_member_args(site, op, f.sig.args.get(1..).unwrap_or_default());
        }
        if f.generated == Some(index::Accessor::Constructor) {
            return Some(Value::plain(Object(class.to_owned())));
        }
        if argc == 0
            && matches!(
                f.generated,
                Some(index::Accessor::Read | index::Accessor::Property | index::Accessor::Fluent)
            )
            && let Some(field) = value.field(method)
        {
            return Some(field);
        }
        let mut result = Value::plain(instantiate(&f.sig, Some(&value.ty), op));
        if result.ty == Unknown
            && let Some(index::ResultSource::Path(path)) = &f.result_source
        {
            let input = if path.input == 0 {
                Value {
                    ty: value.ty.clone(),
                    class: value.class.clone(),
                }
            } else {
                Value::plain(op.arguments.get(path.input - 1).map_or(Unknown, |k| k.ty()))
            };
            if let Some(inferred) = self.follow(input, path, depth, None) {
                result = inferred;
            }
        }
        result.class = match &f.instance {
            Some(Instance::Fixed(s)) => Some(s.clone()),
            Some(Instance::Invocant) => Some(class.into()),
            None => result.class,
        };
        if !f.annotated
            && let Some(spec) = api
        {
            result.class = result.class.or_else(|| spec.class(class));
            if result.ty == Unknown {
                result.ty = spec.value(Some(class), argc, op.arguments.first().map(|k| k.ty()));
            }
        }
        Some(result)
    }

    pub(super) fn specialize_result(
        &mut self,
        call: Call<'_, '_>,
        plan: &mut Resolution<'_>,
        args: &[(Expr<'_>, Ty)],
    ) {
        let (Some(source), Target::Checked(target)) = (plan.result_source, &mut plan.target) else {
            return;
        };
        if plan.recursive
            || args.len() < target.minimum
            || (target.tail == Tail::Fixed && args.len() > target.sig.args.len())
        {
            return;
        }
        let path = match source {
            index::ResultSource::DefinedIf(i) => {
                if let Some((arg, input)) = guard_argument(call, args, *i) {
                    if input.definitely_defined() {
                        target.sig.ret = target.sig.ret.defined();
                    } else if let Some(position) = self.input_position(*arg) {
                        self.body
                            .values
                            .defined_calls
                            .insert(call.site.id(), position);
                    }
                }
                return;
            }
            _ if target.sig.ret != Unknown => return,
            index::ResultSource::Path(path) => path,
            index::ResultSource::NamedFields => {
                if call.nodes.len()
                    == args
                        .len()
                        .saturating_sub(usize::from(call.kind == Kind::Method))
                    && !call
                        .nodes
                        .iter()
                        .any(|n| lists::spread_node(*n) || n.kind() == "hash")
                    && let Some(fields) = args.get(1..).and_then(named_fields)
                {
                    target.sig.ret = Record(fields);
                }
                return;
            }
        };
        let Some((site, ty)) = args.get(path.input) else {
            return;
        };
        let path = self.rebase_path(path, args);
        if let Some(composed) = self.projection(*site).and_then(|p| p.then(&path)) {
            self.remember_projection(call.site, composed);
        }
        let Some(result) = self.project(*site, ty, &path) else {
            return;
        };
        if let Some(class) = result.class
            && self.instance(call.site).is_none()
        {
            self.remember_instance(call.site, Instance::Fixed(class));
        }
        if matches!(result.ty, Never | Unknown) || !result.ty.within_budget() {
            return;
        }
        target.sig.ret = result.ty;
    }
}

// Only literal key/value pairs describe a closed record. Duplicate keys
// follow Perl's last-value-wins semantics. Arguments have already run.
fn named_fields(args: &[(Expr<'_>, Ty)]) -> Option<crate::types::Fields> {
    let (pairs, remainder) = args.as_chunks::<2>();
    let mut fields = crate::types::Fields::new();
    for pair in pairs {
        let key = crate::extension::literal(pair[0].0)?;
        fields.insert(key.to_owned(), (pair[1].1.clone(), false));
    }
    remainder.is_empty().then_some(fields)
}

fn instantiate(sig: &Sig, receiver: Option<&Ty>, op: &Operation) -> Ty {
    if sig.vars.is_empty() {
        return sig.ret.clone();
    }
    let mut bindings = Bindings::new();
    let actual = receiver
        .cloned()
        .into_iter()
        .chain(op.arguments.iter().map(|k| k.ty()));
    for (expected, got) in sig.args.iter().zip(actual) {
        expected.bind(&got, &mut bindings)
    }
    sig.ret.subst(&bindings)
}

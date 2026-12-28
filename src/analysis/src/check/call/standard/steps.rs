//! Apply checked projections to observations from a single invocation.
//! This pass never evaluates an argument or changes a destination.
use super::*;
use crate::types::reduction::Value;
use crate::{
    extension::literal,
    stdlib::{Destination, Projection, Step},
};

pub(super) struct Frame {
    pub first: Option<Ty>,
    pub key: Ty,
    pub value: Ty,
    pub bindings: Bindings,
    pub list: Option<Ty>,
    pub reuse: bool,
}
impl Default for Frame {
    fn default() -> Self {
        Self {
            first: None,
            key: Unknown,
            value: Unknown,
            bindings: Bindings::new(),
            list: None,
            reuse: false,
        }
    }
}

impl Check<'_> {
    pub(super) fn transform(
        &mut self,
        site: Expr<'_>,
        op: &crate::types::reduction::Function,
        seq: Ty,
    ) -> Ty {
        op.run(vec![Value::Seq(seq)])
            .and_then(Value::ty)
            .unwrap_or_else(|reason| {
                self.out.emit(site.span(), "Unchecked", reason);
                Unknown
            })
    }

    pub(super) fn apply_steps(
        &mut self,
        site: Expr<'_>,
        args: &[Expr<'_>],
        spec: &Builtin<'static>,
        mut result: Ty,
        mut frame: Frame,
    ) -> Option<Ty> {
        let name = spec.name;
        let mut head = None;
        let mut hit = false;
        for step in &spec.plan.steps {
            match *step {
                Step::Scan(ref alphabet, i, data) => {
                    let input = args.get(data).copied();
                    let exact = input
                        .and_then(literal)
                        .filter(|s| s.is_ascii())
                        .map(str::len);
                    let minimum = input.map_or(0, |x| self.minimum_bytes(x));
                    let Some((first, list)) = literal(args[i]).and_then(|fmt| {
                        crate::stdlib::layout::fields(alphabet, fmt, exact, minimum)
                    }) else {
                        self.unknown_effect();
                        self.out.emit(
                            site.span(),
                            "Unchecked",
                            format!("{name} depends on a dynamic or unsupported layout"),
                        );
                        return Some(builtins::contexts(Unknown, Unknown.array()));
                    };
                    head = Some(first);
                    frame.list = Some(list);
                }
                Step::Context(ref which) => {
                    let list = frame.list.take().expect("validated list");
                    let scalar = match which {
                        Projection::Measured => head.take().expect("checked layout projection"),
                        Projection::Computed(op) => self.transform(site, op, list.clone()),
                        Projection::Declared => lists::scalar_projection(result),
                    };
                    result = builtins::contexts(scalar, list);
                }
                Step::Singleton => {
                    if let Context(s, l) = &result
                        && matches!(&**l,Tuple(ts) if ts.len()==1 && ts[0]==**s && !matches!(**s,Union(_)|Undef))
                    {
                        result = *s.clone();
                    }
                }
                Step::Transform(op) => {
                    frame.list =
                        Some(self.transform(site, op, frame.list.take().expect("checked list")));
                    head = None;
                }
                Step::Bind(var, key) => {
                    frame.bindings.insert(
                        var.into(),
                        if key {
                            frame.key.clone()
                        } else {
                            frame.value.clone()
                        },
                    );
                }
                Step::PreserveRecords => {
                    if matches!(frame.value, Record(_))
                        && self.contracted_container(aggregate_base(args[0]))
                    {
                        self.body.values.record_results.insert(site.id());
                    }
                }
                Step::TextPath => {
                    if let Some(ty) = &frame.first {
                        self.text_operand(args[0], ty, index::TextUse::FileTest);
                    }
                }
                Step::Cache(key, ref want) => {
                    hit = frame.reuse && self.body.flow.facts.cache == Some(key);
                    if frame.reuse || frame.first.as_ref() == Some(want) {
                        self.body.tests.cache_tests.insert(site.id(), key);
                    }
                }
                Step::SuccessOnHit => {
                    if hit
                        && let Context(_, list) = &mut result
                        && let Some(projected) = self.body.tests.success_lists.get(&site.id())
                    {
                        **list = projected.clone();
                    }
                }
                Step::Project(Destination::CachedResult, _) if !hit => (),
                Step::Project(target, ref op) => {
                    let value = self.site_value(site, args, op, &result, Some(&frame));
                    match (target, value) {
                        (
                            Destination::Result | Destination::CachedResult,
                            Some(Value::Type(ty)),
                        ) => result = ty,
                        (Destination::List, Some(Value::Seq(ty))) => {
                            if let Context(_, list) = &mut result {
                                **list = ty;
                            }
                        }
                        (Destination::Success, Some(Value::Seq(ty))) => {
                            self.body.tests.success_lists.insert(site.id(), ty);
                        }
                        (Destination::Minimum, Some(Value::Int(Some(n)))) => {
                            if let Ok(n) = usize::try_from(n) {
                                self.body.tests.byte_bounds.insert(site.id(), n);
                            }
                        }
                        _ => (),
                    }
                }
                Step::EffectWhen(ref op, ref row, escape) => {
                    if self.effect_applies(site, args, op) {
                        if let Some(i) = escape {
                            self.escaped(args[i], true);
                        }
                        self.observe(site, name, row);
                    }
                }
            }
        }
        if matches!(spec.plan.eval, Eval::Sentinel(_)) && !hit {
            self.body.flow.facts.cache = None;
        }
        Some(if spec.sig.vars.is_empty() {
            result
        } else {
            result.subst(&frame.bindings)
        })
    }
}

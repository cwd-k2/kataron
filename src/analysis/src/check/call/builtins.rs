//! Context and mutation rules for Perl operations. User declarations and
//! configured signatures take precedence over the built-in fallback.
use super::*;

pub(in crate::check) use crate::types::contexts;

impl Check<'_> {
    // keys, values and each consume a container, not a flattened key/value
    // list. In particular, evaluate the operand of %{...} in scalar context.
    fn iteration_types(&mut self, item: Expr<'_>) -> (Ty, Ty) {
        if matches!(item.kind(), "hash" | "hash_deref_expression") {
            let base = aggregate_base(item);
            let ty = if base.id() == item.id() {
                self.read(item)
            } else {
                self.scalar(base)
            };
            return (Str, self.hash_values(item, ty));
        }
        match self.list_value(item) {
            ty @ (Hash(_) | Record(_)) => (Str, self.hash_values(item, ty)),
            Tuple(xs) => (Int, xs.into_iter().fold(Never, Ty::join)),
            Array(t) => (Int, *t),
            _ if matches!(item.kind(), "array" | "array_deref_expression") => (Int, Unknown),
            _ => (Unknown, Unknown),
        }
    }

    fn hash_values(&mut self, item: Expr<'_>, ty: Ty) -> Ty {
        if let Some(value) = self.hash_read_value(&ty) {
            return value;
        }
        match ty {
            Hash(t) => *t,
            Record(fields) => fields.into_values().map(|(v, _)| v).fold(Never, Ty::join),
            Union(arms) => arms
                .into_iter()
                .map(|t| self.hash_values(item, t))
                .fold(Never, Ty::join),
            Unknown | Object(_) | Open(..) => Unknown,
            Never => Never,
            other => {
                self.out.emit(
                    item.span(),
                    "Unchecked",
                    format!("cannot establish hash reference from {other}"),
                );
                Unknown
            }
        }
    }

    pub(super) fn edit_text(&mut self, n: Expr<'_>, args: &[Expr<'_>]) {
        if args.is_empty() {
            self.edit_string(n, Binding::Named("$_".into()));
        }
        for arg in args {
            let before = self.scalar(*arg);
            let target = arg.field("left").unwrap_or(*arg);
            let target = target.field("variable").unwrap_or(target);
            let key = self.program.binding(target);
            if target.kind() == "array" {
                self.forget(&key);
                if let Some(slot) = self.env.get_mut(&key) {
                    self.body.flow.writes.extend(&slot.origins);
                    if let Array(item) = &mut slot.current {
                        **item = item.as_ref().clone().join(Str);
                    }
                }
            } else if target.kind() == "scalar" {
                self.edit_string(target, key);
            } else if matches!(
                target.kind(),
                "hash_element_expression" | "array_element_expression"
            ) {
                self.store_element(target, &before.join(Str));
            } else {
                self.out.emit(
                    target.span(),
                    "Unchecked",
                    "cannot track string mutation destination",
                );
            }
        }
    }
    pub(super) fn attach_class(&mut self, n: Expr<'_>, args: &[Expr<'_>]) -> Ty {
        let target = if args[0].kind() == "autoquoted_bareword" && args[0].text().starts_with(r"\%")
        {
            self.env
                .get(&Binding::Named(args[0].text()[1..].into()))
                .map_or(Hash(Box::new(Unknown)), |s| s.current.clone())
        } else {
            self.scalar(args[0])
        };
        if let Some(class) = args.get(1) {
            self.scalar(*class);
        }
        if matches!(target, Str | Num | Int | Bool | Undef) {
            self.out
                .emit(args[0].span(), "TypeMismatch", "bless needs a reference");
        }
        self.bless(n, args);
        if let Some(identity) = self.instance(n) {
            let pkg = match &identity {
                index::Instance::Fixed(name) => name.as_str(),
                index::Instance::Invocant => &self.pkg,
            };
            self.idx.read_class(pkg);
            if let Some(layout) = self.layouts.hash_layout(pkg) {
                let (instance, fields) = layout.construct(&target);
                if let Some(fields) = fields {
                    self.check_arg(args[0], &fields, &target, "blessed fields");
                }
                return instance;
            }
        }
        target
    }

    pub(super) fn stack_frame(&mut self, args: &[Expr<'_>], result: Ty, short: usize) -> Ty {
        for &arg in args {
            self.scalar(arg);
        }
        let Context(scalar, list) = result else {
            return Unknown;
        };
        let Tuple(mut fields) = *list else {
            return Unknown;
        };
        if args.is_empty() {
            fields.truncate(short);
        }
        if !args.is_empty()
            || !(self.body.params.open || self.env.contains_key(&Binding::Named("@_".into())))
        {
            fields = fields.into_iter().map(Ty::nullable).collect();
        }
        contexts(*scalar, Tuple(fields))
    }
    pub(super) fn project_container(
        &mut self,
        n: Expr<'_>,
        arg: Expr<'_>,
        spec: &crate::stdlib::Builtin,
    ) -> Ty {
        use crate::stdlib::Evaluation::*;
        let (key, value) = self.iteration_types(arg);
        let mut params = Bindings::new();
        match spec.eval {
            Keys => {
                params.insert(spec.sig.vars[0].clone(), key);
            }
            Values => {
                if matches!(value, Record(_)) && self.contracted_container(aggregate_base(arg)) {
                    self.body.values.record_results.insert(n.id());
                }
                params.insert(spec.sig.vars[0].clone(), value);
            }
            Pair => {
                self.body
                    .tests
                    .each_value_defined
                    .insert(n.span().start, value.definitely_defined());
                params.insert(spec.sig.vars[0].clone(), key);
                params.insert(spec.sig.vars[1].clone(), value);
            }
            _ => unreachable!(),
        }
        spec.sig.ret.subst(&params)
    }

    pub(super) fn delete_slot(&mut self, nodes: &[Expr<'_>]) -> Ty {
        let args: Vec<_> = nodes.iter().map(|&arg| (arg, self.expr(arg))).collect();
        if let Some(field) = nodes.first()
            && let Some(base) = field.first()
        {
            self.check_slot_write(*field);
            let binding = self.element_binding(*field, base);
            let key = field.field("key");
            if let Some(name) = key.and_then(crate::extension::literal)
                && self
                    .record_contracts(&binding)
                    .any(|fields| fields.get(name).is_some_and(|(_, optional)| !optional))
            {
                self.out.emit(
                    field.span(),
                    "TypeMismatch",
                    format!("cannot delete required field {name}"),
                );
            }
            self.write_binding(binding, Store::Delete(key.map(|k| k.text())))
        }
        // The operand was read before the write. Deleting an
        // absent key returns undef, slices have list semantics.
        match args.as_slice() {
            [(field, old)]
                if matches!(
                    field.kind(),
                    "hash_element_expression" | "array_element_expression"
                ) =>
            {
                old.clone().nullable()
            }
            _ => Unknown,
        }
    }
}

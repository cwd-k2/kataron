//! Context and mutation rules for Perl operations. User declarations and
//! configured signatures take precedence over the built-in fallback.
use super::*;

pub(in crate::check) use crate::types::contexts;

impl Check<'_> {
    // keys, values and each consume a container, not a flattened key/value
    // list. In particular, evaluate the operand of %{...} in scalar context.
    pub(super) fn iteration_types(&mut self, item: Expr<'_>) -> (Ty, Ty) {
        if matches!(item.kind(), "hash" | "hash_deref_expression") {
            let base = aggregate_base(item);
            let ty = if base.id() == item.id() {
                self.read(item)
            } else {
                self.scalar(base)
            };
            if ty == Never {
                return (Never, Never);
            }
            return (Str, self.hash_values(item, ty));
        }
        match self.list_value(item) {
            Never => (Never, Never),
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

    pub(super) fn edit_text(&mut self, n: Expr<'_>, args: &[Expr<'_>]) -> Option<()> {
        if args.is_empty() {
            self.edit_string(n, Binding::Named("$_".into()));
        }
        let mut pending = Vec::new();
        for &arg in args {
            let before = self.scalar(arg);
            if before == Never {
                return None;
            }
            pending.push((arg, before));
        }
        for (arg, before) in pending {
            let target = arg.field("left").unwrap_or(arg);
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
        Some(())
    }
    pub(super) fn project_instance(&mut self, n: Expr<'_>, arg: Expr<'_>, target: Ty) -> Ty {
        if let Some(identity) = self.instance(n) {
            let pkg = match &identity {
                index::Instance::Fixed(name) => name.as_str(),
                index::Instance::Invocant => &self.pkg,
            };
            self.idx.read_class(pkg);
            if let Some(layout) = self.layouts.hash_layout(pkg) {
                let (instance, fields) = layout.construct(&target);
                if let Some(fields) = fields {
                    self.check_arg(arg, &fields, &target, "instance fields");
                }
                return instance;
            }
        }
        target
    }

    pub(super) fn delete_slot(
        &mut self,
        nodes: &[Expr<'_>],
        op: &crate::types::reduction::Function,
    ) -> Ty {
        let mut args = Vec::new();
        for &arg in nodes {
            let value = self.expr(arg);
            if value == Never {
                return Never;
            }
            args.push((arg, value));
        }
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
            let op = Store::Delete(key.map(|k| k.text()));
            self.field_aliases(*field, op);
            if !matches!(
                base.kind(),
                "hash_element_expression" | "array_element_expression"
            ) {
                self.write_binding(binding, op)
            }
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
                use crate::types::reduction::Value;
                op.run(vec![Value::Type(old.clone())])
                    .and_then(Value::ty)
                    .unwrap_or_else(|reason| {
                        self.out.emit(field.span(), "Unchecked", reason);
                        Unknown
                    })
            }
            _ => Unknown,
        }
    }
}

//! Destructive list reads. The value returned by pop or shift and the
//! remaining contents of the storage have different joins.
use super::*;

use crate::types::reduction::Value;

impl Edit<'_> {
    fn project_sequence(self, source: Ty) -> Option<(Ty, Ty)> {
        let transfer = self.apply(source, 0, None).ok()?;
        Some((transfer.result, transfer.after))
    }
    fn split(self, items: Vec<Ty>) -> Option<(Ty, Vec<Ty>)> {
        let (item, Tuple(rest)) = self.project_sequence(Tuple(items))? else {
            return None;
        };
        Some((item, rest))
    }
}

// Keep the original operation's fixed-shape and minimum-length rules for
// non-nullable inputs. Reject the entire transfer if any arm is invalid.
fn vivifying_removal(ty: &Ty, removal: Edit) -> Option<(Ty, Ty)> {
    let alternatives = match ty {
        Undef => &[][..],
        Union(arms) if arms.contains(&Undef) => arms,
        _ => return None,
    };
    let (mut result, empty) = removal.split(vec![])?;
    let mut storage = TupleRef(empty);
    for arm in alternatives {
        match arm {
            Undef => (),
            Array(_) => {
                let (removed, remaining) = removal.project_sequence(arm.clone())?;
                result = result.join(removed);
                storage = storage.join(remaining);
            }
            TupleRef(items) => {
                let (item, items) = removal.split(items.clone())?;
                result = result.join(item);
                storage = storage.join(TupleRef(items));
            }
            _ => return None,
        }
    }
    Some((result, storage))
}

impl Check<'_> {
    fn unresolved_removal(&mut self, n: Expr<'_>, key: &Binding) -> Ty {
        self.resize_array(key);
        self.out
            .emit(n.span(), "Unchecked", "cannot compute remaining sequence");
        Unknown
    }

    // Only genuine scalar lvalues can be tracked across destructive operations.
    pub(super) fn implicit_edit(
        &mut self,
        n: Expr<'_>,
        array: Option<Expr<'_>>,
        removal: Edit,
    ) -> Ty {
        let EditInputs::Implicit {
            local,
            global,
            advance,
            row: project,
        } = removal.inputs
        else {
            unreachable!()
        };
        let key = array.map_or_else(
            || Binding::Named(if n.inside_subroutine() { local } else { global }.into()),
            |arg| self.program.binding(aggregate_base(arg)),
        );
        if advance && key == Binding::Named("@_".into()) {
            self.body
                .params
                .change_arguments(Arguments::Shifted(n.span().start, n.span().end));
        }
        let ty = if let Some(arg) = array {
            let (ty, flexible) = self.array_target(arg);
            if ty == Never {
                return Never;
            }
            // Destructive array dereference vivifies a writable undef
            // lexical. A fixed storage contract still bounds that write.
            let base = aggregate_base(arg);
            if flexible
                && base.kind() == "scalar"
                && base.id() != arg.id()
                && let Some((removed, remaining)) = vivifying_removal(&ty, removal)
            {
                // Copies share the existing reference but not the new container
                // created in the undefined arm. Keep both possibilities.
                if let Some(slot) = self.env.get(&key) {
                    let ids = slot.origins.clone();
                    for (other, alias) in &mut self.env {
                        if *other != key && !alias.origins.is_disjoint(&ids) {
                            alias.current = alias.current.clone().join(remaining.clone());
                            alias.relation = Relation::None;
                            alias.shape = None;
                            alias.witnesses = None;
                        }
                    }
                }
                self.mutate_slot(
                    base,
                    key,
                    Mutation::Replace(remaining),
                    "array autovivification",
                );
                return removed;
            }
            if let TupleRef(items) = &ty
                && flexible
                && !self.env.contains_key(&key)
            {
                return items.iter().cloned().fold(Undef, Ty::join);
            }
            ty
        } else {
            self.incoming(&key)
        };
        let available = self.env.get(&key).map_or(0, Slot::minimum_length);
        let numeric = self.env.get(&key).is_some_and(|s| s.numeric);
        if let Some(row) = self.env.get(&key).and_then(Slot::argument_row) {
            let args = vec![
                Value::Seq(Tuple(row.prefix.to_vec())),
                Value::Type(row.rest.clone()),
                Value::Int(available.try_into().ok()),
            ];
            let Some(
                [
                    Value::Seq(Tuple(prefix)),
                    Value::Type(rest),
                    Value::Type(item),
                    Value::Int(Some(minimum)),
                ],
            ) = project.run(args).ok().and_then(|v| v.product().ok())
            else {
                return self.unresolved_removal(n, &key);
            };
            let Ok(minimum) = usize::try_from(minimum) else {
                return self.unresolved_removal(n, &key);
            };
            self.resize_array(&key);
            self.env
                .get_mut(&key)
                .unwrap()
                .set_arguments(&prefix, &rest, minimum);
            return item;
        }
        self.resize_array(&key);
        if let Some(s) = self.env.get_mut(&key) {
            s.numeric = numeric;
        }
        match ty {
            Tuple(items) => {
                if self.binding_bound(&key).is_some() {
                    self.out
                        .emit(n.span(), "TypeMismatch", "cannot resize a fixed tuple");
                    return Unknown;
                }
                if items.is_empty()
                    && self.body.params.open
                    && array.is_none_or(crate::ir::is_arguments)
                {
                    return Unknown;
                }
                let Some((item, items)) = removal.split(items) else {
                    return self.unresolved_removal(n, &key);
                };
                if let Some(slot) = self.env.get_mut(&key) {
                    // The inferred @_ tuple describes only the consumed
                    // prefix. The remainder may still feed a loop or map.
                    slot.current = if self.body.params.open
                        && items.is_empty()
                        && matches!(&key, Binding::Named(name) if name == "@_")
                    {
                        Unknown.array()
                    } else {
                        Tuple(items)
                    }
                }
                item
            }
            TupleRef(items)
                if self.binding_bound(&key).is_none() && self.env.contains_key(&key) =>
            {
                let Some((item, items)) = removal.split(items) else {
                    return self.unresolved_removal(n, &key);
                };
                let ids = self.env[&key].origins.clone();
                for slot in self
                    .env
                    .values_mut()
                    .filter(|s| !s.origins.is_disjoint(&ids))
                {
                    slot.current = TupleRef(items.clone());
                }
                item
            }
            TupleRef(_) => {
                self.out
                    .emit(n.span(), "TypeMismatch", "cannot resize a fixed tuple");
                Unknown
            }
            Union(alternatives)
                if alternatives
                    .iter()
                    .all(|t| matches!(t, Tuple(_) | Array(_))) =>
            {
                let mut result = Never;
                let mut remaining = Never;
                for t in alternatives {
                    let Some((item, rest)) = removal.project_sequence(t) else {
                        return self.unresolved_removal(n, &key);
                    };
                    result = result.join(item);
                    remaining = remaining.join(rest);
                }
                if let Some(slot) = self.env.get_mut(&key) {
                    slot.current = remaining;
                }
                result
            }
            source @ Array(_) => {
                let Ok(change) = removal.apply(source, available, None) else {
                    return self.unresolved_removal(n, &key);
                };
                if let Some(slot) = self.env.get_mut(&key) {
                    slot.current = change.after;
                    slot.require_length(change.minimum)
                }
                change.result
            }
            Unknown if array.is_none_or(crate::ir::is_arguments) => Unknown,
            Unknown => {
                self.out
                    .emit(n.span(), "Unchecked", "cannot establish array for removal");
                Unknown
            }
            t => {
                self.out.emit(
                    n.span(),
                    "TypeMismatch",
                    format!("cannot remove an item from {t}"),
                );
                Unknown
            }
        }
    }
}

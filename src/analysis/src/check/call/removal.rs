//! Destructive list reads. The value returned by pop or shift and the
//! remaining contents of the storage have different joins.
use super::*;

fn take_end(items: &mut Vec<Ty>, front: bool) -> Ty {
    if items.is_empty() {
        Undef
    } else {
        items.remove(if front { 0 } else { items.len() - 1 })
    }
}

// Keep the original operation's fixed-shape and minimum-length rules for
// non-nullable inputs. Reject the entire transfer if any arm is invalid.
fn vivifying_removal(ty: &Ty, front: bool) -> Option<(Ty, Ty)> {
    let alternatives = match ty {
        Undef => return Some((Undef, TupleRef(vec![]))),
        Union(arms) if arms.contains(&Undef) => arms,
        _ => return None,
    };
    let mut result = Undef;
    let mut storage = TupleRef(vec![]);
    for arm in alternatives {
        match arm {
            Undef => (),
            Array(item) => {
                result = result.join(*item.clone());
                storage = storage.join(arm.clone());
            }
            TupleRef(items) => {
                let mut items = items.clone();
                result = result.join(take_end(&mut items, front));
                storage = storage.join(TupleRef(items));
            }
            _ => return None,
        }
    }
    Some((result, storage))
}

impl Check<'_> {
    // Only genuine scalar lvalues can be tracked across destructive operations.
    pub(super) fn remove_item(&mut self, n: Expr<'_>, array: Option<Expr<'_>>, front: bool) -> Ty {
        let key = array.map_or_else(
            || Binding::Named(if n.inside_subroutine() { "@_" } else { "@ARGV" }.into()),
            |arg| self.program.binding(aggregate_base(arg)),
        );
        if front && key == Binding::Named("@_".into()) {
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
                && let Some((removed, remaining)) = vivifying_removal(&ty, front)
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
            let item = if front {
                row.at(0)
            } else {
                // Any optional position or the last required one can be last.
                let last = row.elements_from(available.saturating_sub(1));
                if available == 0 {
                    last.nullable()
                } else {
                    last
                }
            };
            let remaining = front.then(|| (row.prefix[1..].to_vec(), row.rest.clone()));
            self.resize_array(&key);
            let slot = self.env.get_mut(&key).unwrap();
            if let Some((prefix, rest)) = remaining {
                slot.set_arguments(&prefix, &rest, available.saturating_sub(1));
            } else {
                slot.require_length(available.saturating_sub(1));
            }
            return item;
        }
        self.resize_array(&key);
        if let Some(s) = self.env.get_mut(&key) {
            s.numeric = numeric;
        }
        match ty {
            Tuple(mut items) => {
                if self.binding_bound(&key).is_some() {
                    self.out
                        .emit(n.span(), "TypeMismatch", "cannot resize a fixed tuple");
                    return Unknown;
                }
                if items.is_empty() {
                    return if self.body.params.open && array.is_none_or(crate::ir::is_arguments) {
                        Unknown
                    } else {
                        Undef
                    };
                }
                let item = take_end(&mut items, front);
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
            TupleRef(mut items)
                if self.binding_bound(&key).is_none() && self.env.contains_key(&key) =>
            {
                if items.is_empty() {
                    return Undef;
                }
                let item = take_end(&mut items, front);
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
                    if let Array(item) = t {
                        result = result.join(item.clone().nullable());
                        remaining = remaining.join(Array(item));
                        continue;
                    }
                    let Tuple(mut items) = t else { unreachable!() };
                    result = result.join(take_end(&mut items, front));
                    remaining = remaining.join(Tuple(items));
                }
                if let Some(slot) = self.env.get_mut(&key) {
                    slot.current = remaining;
                }
                result
            }
            Array(t) if available > 0 => {
                if let Some(slot) = self.env.get_mut(&key) {
                    slot.require_length(available - 1);
                }
                *t
            }
            Array(t) => t.nullable(),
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

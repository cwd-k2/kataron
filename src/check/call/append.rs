//! Array append/prepend validate storage and preserve list context.
use super::*;
impl Check<'_> {
    pub(super) fn append(&mut self, n: Expr<'_>, name: &str, nodes: &[Expr<'_>]) {
        let base = array_base(nodes[0]);
        let (target, flexible) = self.array_target(nodes[0]);
        self.forget(&self.program.binding(base));
        let mut added = vec![];
        for x in &nodes[1..] {
            if x.kind() == "conditional_expression" && matches!(target, Array(_)) {
                let elem = self.produced_element(*x);
                if let Array(expected) = &target {
                    if !flexible {
                        self.check_arg(*x, expected, &elem, name);
                    }
                }
                added.push(elem);
                continue;
            }
            let t = if flexible && x.kind() == "anonymous_array_expression" {
                self.capture(*x, true)
            } else {
                self.list_value(*x)
            };
            let items = match t {
                Tuple(xs) => xs,
                Array(v) if lists::spread_node(*x) => vec![*v],
                other => vec![other],
            };
            if let Array(elem) = &target {
                if !flexible {
                    for item in &items {
                        self.check_arg(*x, elem, item, name)
                    }
                }
            }
            added.extend(items);
        }
        if flexible
            && matches!(
                base.kind(),
                "hash_element_expression" | "array_element_expression"
            )
        {
            let ty = added.into_iter().fold(
                match target {
                    Array(t) => *t,
                    TupleRef(ts) => ts.into_iter().fold(Never, Ty::join),
                    _ => Never,
                },
                Ty::join,
            );
            self.store_element(base, &ty.array());
            return;
        }
        if flexible && matches!(target, Array(_)) {
            for item in &added {
                self.write_binding(self.program.binding(base), None, item, true);
            }
        }
        if matches!(target, TupleRef(_)) {
            self.out
                .emit(n.span(), "TypeMismatch", "cannot resize a fixed tuple");
        }
        if let Tuple(mut old) = target {
            if let Some(slot) = self.env.get_mut(&self.program.binding(nodes[0])) {
                if self.out.storage.contains_key(&slot.def.start) {
                    self.out
                        .emit(n.span(), "TypeMismatch", "cannot resize a fixed tuple");
                } else {
                    if name == "push" {
                        old.extend(added)
                    } else {
                        added.extend(old);
                        old = added
                    }
                    slot.current = Tuple(old);
                }
            }
        }
    }
}

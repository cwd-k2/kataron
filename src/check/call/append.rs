//! Array append/prepend validate storage and preserve list context.
use super::*;
impl Check<'_> {
    pub(super) fn append(&mut self, n: Expr<'_>, name: &str, nodes: &[Expr<'_>]) {
        let target = self.array_type(nodes[0]);
        self.forget(&self.program.binding(nodes[0]));
        let base = if nodes[0].text().starts_with("@$") {
            nodes[0].first().and_then(Expr::first).unwrap_or(nodes[0])
        } else {
            nodes[0]
        };
        let flexible =
            self.bound(base).is_none() && self.env.contains_key(&self.program.binding(base));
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

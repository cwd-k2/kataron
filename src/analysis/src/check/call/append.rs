//! Array append/prepend validate storage and preserve list context.
use super::*;
impl Check<'_> {
    pub(super) fn append(
        &mut self,
        n: Expr<'_>,
        name: &str,
        front: bool,
        nodes: &[Expr<'_>],
    ) -> Option<()> {
        let base = aggregate_base(nodes[0]);
        let (target, flexible) = self.array_target(nodes[0]);
        if target == Never {
            return None;
        }
        let dest = self.destination(base);
        let mut added = vec![];
        let mut guaranteed = 0;
        for x in &nodes[1..] {
            if x.kind() == "conditional_expression" && matches!(target, Array(_)) {
                let evaluated = self.sequence(x.list());
                if evaluated == Never {
                    return None;
                }
                let elem = crate::types::reduction::elements(evaluated);
                if let Array(expected) = &target
                    && !flexible
                {
                    self.check_arg(*x, expected, &elem, name);
                }
                guaranteed += usize::from(self.single(*x));
                added.push(elem);
                continue;
            }
            let t = if flexible && x.kind() == "anonymous_array_expression" {
                self.capture(*x, true)
            } else {
                self.list_value(*x)
            };
            if t == Never {
                return None;
            }
            guaranteed += if let Tuple(values) = &t {
                values.len()
            } else {
                usize::from(self.single(*x))
            };
            let items = match t {
                Tuple(xs) => xs,
                Array(v) if lists::spread_node(*x) => vec![*v],
                other => vec![other],
            };
            if let Array(elem) = &target
                && !flexible
            {
                for item in &items {
                    self.check_element(*x, elem, item, name)
                }
            }
            added.extend(items);
        }
        let Some(dest) = dest else {
            self.escaped(base, false);
            return Some(());
        };
        let current = dest.current(&self.env).unwrap_or(target);
        let updated = match current {
            TupleRef(_) => {
                self.out
                    .emit(n.span(), "TypeMismatch", "cannot resize a fixed tuple");
                return Some(());
            }
            Tuple(mut old) => {
                if dest.bound.is_some() {
                    self.out
                        .emit(n.span(), "TypeMismatch", "cannot resize a fixed tuple");
                    return Some(());
                }
                if front {
                    added.extend(old);
                    Tuple(added)
                } else {
                    old.extend(added);
                    Tuple(old)
                }
            }
            Array(t) => added.into_iter().fold(*t, Ty::join).array(),
            _ if flexible && !dest.direct() => added.into_iter().fold(Never, Ty::join).array(),
            _ => {
                self.resize_array(&self.program.binding(base));
                return Some(());
            }
        };
        self.commit_array(dest, updated);
        // Argument evaluation can invalidate the old bounds. Only the
        // newly inserted slots are guaranteed even in that case. Avoid
        // rebinding through a scalar reference changed by an argument.
        if base.id() == nodes[0].id()
            && base.kind() == "array"
            && let Some(slot) = self.env.get_mut(&self.program.binding(base))
            && matches!(slot.current, Array(_))
        {
            slot.require_length(guaranteed);
        }
        Some(())
    }
}

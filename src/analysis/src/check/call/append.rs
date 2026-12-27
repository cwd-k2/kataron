//! Array append/prepend validate storage and preserve list context.
use super::*;
use crate::types::reduction::{Function, Value};
impl Check<'_> {
    pub(super) fn append(
        &mut self,
        n: Expr<'_>,
        name: &str,
        combine: &Function,
        nodes: &[Expr<'_>],
    ) -> Option<()> {
        let base = aggregate_base(nodes[0]);
        let (target, flexible) = self.array_target(nodes[0]);
        if target == Never {
            return None;
        }
        let dest = self.destination(base);
        let mut added = lists::ListBuilder::new();
        let mut guaranteed = 0;
        for x in &nodes[1..] {
            let (t, expands) = if flexible && x.kind() == "anonymous_array_expression" {
                (self.capture(*x, true), false)
            } else {
                self.list_item(*x)
            };
            if t == Never {
                return None;
            }
            guaranteed += if let Tuple(values) = &t {
                values.len()
            } else {
                usize::from(self.single(*x))
            };
            if let Array(elem) = &target
                && !flexible
            {
                match &t {
                    Tuple(items) => {
                        for item in items {
                            self.check_element(*x, elem, item, name)
                        }
                    }
                    Array(item) if expands => self.check_element(*x, elem, item, name),
                    _ => self.check_element(*x, elem, &t, name),
                }
            }
            added.add(t, expands);
        }
        let Some(dest) = dest else {
            self.escaped(base, false);
            return Some(());
        };
        let current = dest.current(&self.env).unwrap_or(target);
        let source = match current {
            TupleRef(_) | Tuple(_) if dest.bound.is_some() || matches!(current, TupleRef(_)) => {
                self.out
                    .emit(n.span(), "TypeMismatch", "cannot resize a fixed tuple");
                return Some(());
            }
            Tuple(_) | Array(_) => current,
            _ if flexible && !dest.direct() => Never.array(),
            _ => {
                self.resize_array(&self.program.binding(base));
                return Some(());
            }
        };
        let updated = combine
            .run(vec![Value::Seq(source), Value::Seq(added.finish())])
            .and_then(Value::ty)
            .unwrap_or_else(|reason| {
                self.out.emit(n.span(), "Unchecked", reason);
                Unknown.array()
            });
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

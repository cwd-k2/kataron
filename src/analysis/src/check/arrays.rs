//! Normalize prefix, braced and postfix array dereferences. Read the
//! operand in scalar context. Mutations need the underlying lvalue.
use super::*;

impl Check<'_> {
    pub(super) fn array_type(&mut self, n: Expr<'_>) -> Ty {
        let base = aggregate_base(n);
        if base.id() == n.id() {
            // The binding already determines list context. Project each
            // reaching array before treating its value as a reference.
            return match self.read(n) {
                Union(arms) if arms.iter().all(|v| matches!(v, Array(_) | Tuple(_))) => {
                    arms.into_iter().fold(Never, lists::join_rows)
                }
                value => value,
            };
        }
        let ty = self.scalar(base);
        if matches!(ty, Object(_)) {
            // A class can bless an array or overload array dereferencing.
            return Unknown;
        }
        // A choice of references expands each alternative before joining.
        if let Union(arms) = &ty
            && arms.iter().all(|a| matches!(a, Array(_) | TupleRef(_)))
        {
            return arms
                .iter()
                .cloned()
                .map(|a| match a {
                    Array(t) => *t,
                    TupleRef(v) => v.into_iter().fold(Never, Ty::join),
                    _ => unreachable!(),
                })
                .fold(Never, Ty::join)
                .array();
        }
        ty
    }
    pub(super) fn array_target(&mut self, n: Expr<'_>) -> (Ty, bool) {
        let base = aggregate_base(n);
        let mut root = base;
        let mut binding = self.program.binding(root);
        while matches!(
            root.kind(),
            "hash_element_expression" | "array_element_expression"
        ) {
            let Some(parent) = root.first() else { break };
            binding = self.element_binding(root, parent);
            root = parent;
        }
        let flexible = self.binding_bound(&binding).is_none() && self.env.contains_key(&binding);
        let ty = if matches!(
            base.kind(),
            "hash_element_expression" | "array_element_expression"
        ) {
            self.element(base, true)
        } else {
            self.array_type(n)
        };
        (ty, flexible)
    }
    pub(super) fn resize_array(&mut self, key: &Binding) {
        // Resizing through an alias invalidates all previous size proofs.
        if let Some(slot) = self.env.get(key) {
            let ids = slot.origins.clone();
            self.body.flow.writes.extend(&ids);
            for other in self
                .env
                .values_mut()
                .filter(|s| !s.origins.is_disjoint(&ids))
            {
                other.relation = Relation::None;
                if matches!(other.shape.as_deref(), Some(relations::Shape::Width(_))) {
                    other.shape = None;
                }
            }
        }
        self.forget(key);
    }
}

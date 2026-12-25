//! Widen variable-length tuple storage at loop entries. A later iteration
//! may consume an item produced at the end of an earlier one.
use super::*;

fn element_type(ty: &Ty) -> Option<Ty> {
    match ty {
        Tuple(items) => Some(items.iter().cloned().fold(Never, Ty::join)),
        Array(t) => Some(*t.clone()),
        Union(arms) => arms
            .iter()
            .try_fold(Never, |acc, ty| Some(acc.join(element_type(ty)?))),
        _ => None,
    }
}

impl Check<'_> {
    pub(super) fn widen_loop_arrays(&mut self, n: Expr<'_>) {
        if self.body.preview
            || !self
                .env
                .values()
                .any(|s| matches!(&s.current,Tuple(xs) if !xs.is_empty()))
        {
            return;
        }
        let Some(block) = n.field("block") else {
            return;
        };
        let mut pending = vec![block];
        let mut resized = BTreeSet::new();
        while let Some(node) = pending.pop() {
            if matches!(
                node.kind(),
                "anonymous_subroutine_expression" | "subroutine_declaration_statement"
            ) {
                continue;
            }
            if matches!(node.get("function"), "unshift" | "push" | "splice") {
                if let Some(arg) = node
                    .field("arguments")
                    .and_then(|a| a.list().first().copied())
                    .filter(|v| v.kind() == "array")
                {
                    let key = self.program.binding(arg);
                    if self.binding_bound(&key).is_none()
                        && self
                            .env
                            .get(&key)
                            .is_some_and(|s| matches!(&s.current,Tuple(xs) if !xs.is_empty()))
                    {
                        resized.insert(key);
                    }
                }
            }
            pending.extend(node.children());
        }
        if resized.is_empty() {
            return;
        }
        // Reuse the real transfer functions. Keep dependencies but discard
        // provisional diagnostics, return types and effects. Nested previews
        // are disabled, so the cost is bounded by one extra pass per loop.
        let saved = self.env.clone();
        let body = self.body.clone();
        let arrays = self.array_items.clone();
        let constants = self.constants.clone();
        let mut scratch = Report::default();
        scratch.storage.clone_from(&self.out.storage);
        std::mem::swap(self.out, &mut scratch);
        self.body.preview = true;
        self.iteration(n);
        std::mem::swap(self.out, &mut scratch);
        let end = std::mem::replace(&mut self.env, saved);
        self.body = body;
        self.array_items = arrays;
        self.constants = constants;
        for key in resized {
            let Some(slot) = self.env.get_mut(&key) else {
                continue;
            };
            let Some(next) = end
                .get(&key)
                .filter(|s| s.def == slot.def && s.current != slot.current)
            else {
                continue;
            };
            if let (Some(a), Some(b)) = (element_type(&slot.current), element_type(&next.current)) {
                let ty = a.clone().join(b);
                if ty == a {
                    continue;
                }
                if !ty.uncertain() && ty.within_budget() {
                    slot.current = ty.array();
                    slot.relation = Relation::None;
                    slot.shape = None;
                }
            }
        }
    }
}

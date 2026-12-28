//! At a loop head, a read may observe a write or a changed referent from
//! any preceding iteration. Preview transfers do not publish diagnostics.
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
    // Keep dependencies but isolate provisional types, diagnostics, effects
    // and loop-local exits. A preview never initiates another preview.
    fn preview_loop(
        &mut self,
        run: impl std::ops::FnOnce(&mut Self),
    ) -> (Env, Vec<(Destination, Destination)>) {
        let saved = self.env.clone();
        let body = self.body.clone();
        let arrays = self.array_items.clone();
        let constants = self.constants.clone();
        let unary_sites = self.unary_sites.clone();
        let mut scratch = Report::default();
        scratch.storage.clone_from(&self.out.storage);
        std::mem::swap(self.out, &mut scratch);
        self.body.preview = true;
        run(self);
        std::mem::swap(self.out, &mut scratch);
        let end = std::mem::replace(&mut self.env, saved);
        let links = std::mem::replace(&mut self.body, body).flow.links;
        self.array_items = arrays;
        self.constants = constants;
        self.unary_sites = unary_sites;
        (end, links)
    }

    pub(super) fn widen_loop_records(&mut self, n: Expr<'_>, plan: crate::ir::Iteration<'_>) {
        let record = |ty: &Ty| {
            matches!(ty, Record(_) | Open(..))
                || matches!(ty, Union(arms) if arms.iter().any(|arm| matches!(arm, Record(_) | Open(..))))
        };
        if self.body.preview || !self.env.values().any(|s| record(&s.current)) {
            return;
        }
        // A chain of copies can take several trips to carry a reference
        // to the writer. Join both the points-to sets and the field values.
        for _ in 0..16 {
            let (end, links) = self.preview_loop(|check| {
                let entry = check.env.clone();
                let mut before = entry.clone();
                let (_, continues) = check.loop_pass(n, plan, &mut before);
                let frame = check.body.flow.loop_exits.pop().unwrap();
                if !continues {
                    check.env.clone_from(&entry);
                }
                for edge in frame.redo.into_iter().chain(frame.next) {
                    check.merge(entry.clone(), check.env.clone(), edge, &Void, &Void);
                }
                check.merge(entry.clone(), entry, check.env.clone(), &Void, &Void);
            });
            let mut changed = self.body.flow.links != links;
            self.body.flow.links = links;
            for (key, prior) in &mut self.env {
                if let Some(next) = end.get(key)
                    && (record(&prior.current) || record(&next.current))
                    && next != prior
                {
                    prior.clone_from(next);
                    changed = true;
                }
            }
            if !changed {
                return;
            }
            self.body.flow.facts.fields.clear();
        }
        self.out.emit(
            n.span(),
            "Unchecked",
            "loop record aliases did not stabilize",
        );
    }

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
            if crate::stdlib::array_write(node.get("function"), true)
                && let Some(arg) = node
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
            pending.extend(node.children());
        }
        if resized.is_empty() {
            return;
        }
        let (end, _) = self.preview_loop(|check| {
            check.iteration(n);
        });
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

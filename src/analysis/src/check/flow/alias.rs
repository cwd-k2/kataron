//! Direct references share an origin. Join origin sets at control-flow
//! merges. Keep the storage contract separate from transient branch facts.
use super::*;

impl Check<'_> {
    pub(in crate::check) fn alias(&mut self, to: Expr<'_>, rhs: Expr<'_>) {
        let key = self.program.binding(to);
        let Some(slot) = self.env.get(&key) else {
            return;
        };
        let rhs = crate::ir::value_site(rhs);
        let record_choice = matches!(&slot.current, Union(arms)
            if arms.iter().all(|arm| matches!(arm, Record(_) | Open(..) | Undef)));
        let optional_array = matches!(&slot.current, Union(arms)
            if arms.iter().all(|arm| matches!(arm, Array(_) | TupleRef(_) | Undef)));
        // An open scalar can carry a mutable reference. Keep origins on
        // plain copies even before a dereference reveals the storage kind.
        let open_copy = slot.current == Unknown && rhs.kind() == "scalar" && to.kind() == "scalar";
        if !open_copy
            && !optional_array
            && !record_choice
            && !matches!(
                slot.current,
                ScalarRef(_) | Record(_) | Open(..) | Array(_) | Hash(_) | TupleRef(_)
            )
        {
            return;
        }
        // A scalar conditional copies one reference. Both operands may
        // alias the result, even when their field types are identical.
        let inst = self.program.instruction(rhs);
        if to.kind() == "scalar"
            && inst.op == Op::Select
            && let [_, yes, no] = inst.inputs.as_slice()
            && (record_choice
                || optional_array
                || matches!(slot.current, Record(_) | Open(..) | Array(_)))
        {
            let arm = |v| {
                let v = crate::ir::value_site(v);
                (v.kind() == "scalar")
                    .then(|| self.env.get(&self.program.binding(v)))
                    .flatten()
            };
            let (left, right) = (arm(*yes), arm(*no));
            let mut ids = BTreeSet::from([to.span().start]);
            for source in [left, right].into_iter().flatten() {
                ids.extend(&source.origins);
            }
            let identity = left
                .and_then(|l| l.identity)
                .filter(|id| right.is_some_and(|r| r.identity == Some(*id)));
            let target = self.env.get_mut(&key).unwrap();
            target.identity = identity.or(Some(to.span().start));
            target.origins = ids;
            self.link_references(to, rhs);
            return;
        }
        let from = if rhs.kind() == "refgen_expression" {
            rhs.first().unwrap_or(rhs)
        } else {
            rhs
        };
        // List assignment copies slots into independent array storage.
        // Only taking a reference shares the container itself. References
        // held by the elements retain their ordinary shallow-copy semantics.
        let source = self
            .env
            .get(&self.program.binding(from))
            .filter(|_| to.kind() != "array" || rhs.kind() != "array");
        let mut ids = source.map(|s| s.origins.clone()).unwrap_or_default();
        // A scalar rebound to a fresh container no longer identifies its
        // previous referent. The lexical's storage bound still follows it.
        // Actual array variables, in contrast, keep the same storage.
        let replaced = to.kind() == "scalar"
            && to.span().start != slot.def.start
            && (source.is_some()
                || matches!(
                    rhs.kind(),
                    "anonymous_hash_expression"
                        | "anonymous_array_expression"
                        | "hash_element_expression"
                        | "array_element_expression"
                ));
        ids.insert(if replaced {
            to.span().start
        } else {
            slot.def.start
        });
        let referent = if replaced && let Some(bound) = self.out.storage.get(&slot.def.start) {
            Some(std::sync::Arc::new(bound.clone()))
        } else if matches!(slot.current, Array(_) | TupleRef(_))
            && matches!(
                rhs.kind(),
                "hash_element_expression" | "array_element_expression"
            )
        {
            self.destination(rhs)
                .and_then(|d| d.bound)
                .map(std::sync::Arc::new)
        } else if matches!(slot.current, Record(_))
            && !slot.current.uncertain()
            && (self.body.values.record_results.contains(&rhs.id())
                || matches!(
                    rhs.kind(),
                    "hash_element_expression" | "array_element_expression"
                ) && self.contracted_container(rhs))
        {
            Some(std::sync::Arc::new(slot.current.clone()))
        } else {
            source.and_then(|s| s.referent.clone())
        };
        // An ordinary reference copy sees the same literal until a write
        // through any origin invalidates it. A new binding gets its own fact.
        let literal = source
            .and_then(|s| s.shape.as_ref())
            .filter(|s| matches!(s.as_ref(), relations::Shape::RecordLiteral(_)))
            .cloned();
        // A copy after a join is definite even if the copied target
        // varies by path. Give the pair a fresh witness in that case.
        let identity =
            if source.is_some() && (rhs.kind() != "refgen_expression" || from.kind() == "hash") {
                let source = self.env.get_mut(&self.program.binding(from)).unwrap();
                *source.identity.get_or_insert(to.span().start)
            } else {
                to.span().start
            };
        let target = self.env.get_mut(&key).unwrap();
        target.identity = Some(identity);
        if literal.is_some() && matches!(target.current, Record(_)) {
            target.shape = literal;
        }
        target.origins = ids;
        target.referent = referent;
        self.link_references(to, rhs);
    }
    pub(in crate::check) fn bound(&self, n: Expr<'_>) -> Option<&Ty> {
        self.binding_bound(&self.program.binding(n))
    }
    pub(in crate::check) fn binding_bound(&self, binding: &Binding) -> Option<&Ty> {
        let slot = self.env.get(binding)?;
        self.out
            .storage
            .get(&slot.def.start)
            .or(slot.referent.as_deref())
            .or_else(|| slot.origins.iter().find_map(|i| self.out.storage.get(i)))
    }
    // A resolved writer preserves its storage contract, but a branch
    // refinement of the previous contents is no longer valid. Unknown
    // writers provide no such guarantee.
    pub(in crate::check) fn escaped(&mut self, n: Expr<'_>, checked: bool) {
        let arg = if n.kind() == "refgen_expression" {
            n.first().unwrap_or(n)
        } else if n.kind() == "assignment_expression" {
            n.field("left")
                .and_then(|l| l.field("variable"))
                .unwrap_or(n)
        } else {
            n
        };
        let Some(v) = self.env.get(&self.program.binding(arg)) else {
            return;
        };
        let ids = v.origins.clone();
        self.forget(&self.program.binding(arg));
        self.body.flow.writes.extend(&ids);
        for id in &ids {
            self.body.flow.record_store(*id, &Unknown);
        }
        self.body.flow.facts = Default::default();
        for slot in self
            .env
            .values_mut()
            .filter(|s| !s.origins.is_disjoint(&ids))
        {
            if !checked
                || n.kind() == "refgen_expression"
                || !matches!(slot.shape.as_deref(), Some(relations::Shape::Instance(_)))
            {
                slot.shape = None;
            }
            slot.identity = None;
            slot.relation = Relation::None;
            slot.numeric = false;
            let contract = self
                .out
                .storage
                .get(&slot.def.start)
                .or(slot.referent.as_deref());
            slot.current = match contract {
                Some(t) if checked && !slot.current.uncertain() => t.clone(),
                Some(t @ (Int | Num | Bool | Str))
                    if !slot.current.uncertain() && n.kind() != "refgen_expression" =>
                {
                    t.clone()
                }
                _ if n.kind() == "assignment_expression" && matches!(slot.current, Array(_)) => {
                    Unknown.array()
                }
                _ => Unknown,
            };
        }
    }
}

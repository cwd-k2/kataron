//! Direct references share an origin. Join origin sets at control-flow
//! merges. Keep the storage contract separate from transient branch facts.
use super::*;
impl Check<'_> {
    pub(super) fn alias(&mut self, to: Expr<'_>, rhs: Expr<'_>) {
        let key = self.program.binding(to);
        let Some(slot) = self.env.get(&key) else {
            return;
        };
        if !matches!(
            slot.current,
            ScalarRef(_) | Record(_) | Open(..) | Array(_) | Hash(_) | TupleRef(_)
        ) {
            return;
        }
        let from = if rhs.kind() == "refgen_expression" {
            rhs.first().unwrap_or(rhs)
        } else {
            rhs
        };
        let mut ids = self
            .env
            .get(&self.program.binding(from))
            .map(|s| s.origins.clone())
            .unwrap_or_default();
        ids.insert(slot.def.start);
        self.env.get_mut(&key).unwrap().origins = ids;
    }
    pub(super) fn bound(&self, n: Expr<'_>) -> Option<&Ty> {
        self.binding_bound(&self.program.binding(n))
    }
    pub(super) fn binding_bound(&self, binding: &Binding) -> Option<&Ty> {
        let slot = self.env.get(binding)?;
        self.out
            .storage
            .get(&slot.def.start)
            .or_else(|| slot.origins.iter().find_map(|i| self.out.storage.get(i)))
    }
    pub(super) fn write_binding(
        &mut self,
        binding: Binding,
        key: Option<&str>,
        value: &Ty,
        element: bool,
    ) {
        let Some(slot) = self.env.get(&binding) else {
            return;
        };
        let extend = element && self.binding_bound(&binding).is_none();
        let ids = slot.origins.clone();
        self.body.writes.extend(&ids);
        self.body.facts = Default::default();
        for slot in self
            .env
            .values_mut()
            .filter(|s| !s.origins.is_disjoint(&ids))
        {
            match &mut slot.current {
                Record(fs) | Open(fs, _) => {
                    if let Some(name) = key {
                        let key = name.trim_matches(['\'', '"']);
                        if fs.contains_key(key) || extend && crate::rules::identifier(key) {
                            fs.insert(key.to_owned(), (value.clone(), false));
                        }
                    } else {
                        slot.current = Unknown
                    }
                }
                ScalarRef(t) => **t = value.clone(),
                Array(t) | Hash(t) if value.uncertain() => **t = Unknown,
                Array(_) | Hash(_) | TupleRef(_) | Tuple(_) => {}
                // A write through an unknown reference does not give the
                // container the type of its new element.
                _ if element => slot.current = Unknown,
                _ => slot.current = value.clone(),
            }
        }
    }
    // A resolved writer preserves its storage contract, but a branch
    // refinement of the previous contents is no longer valid. Unknown
    // writers provide no such guarantee.
    pub(super) fn escaped(&mut self, n: Expr<'_>, checked: bool) {
        let arg = if n.kind() == "refgen_expression" {
            n.first().unwrap_or(n)
        } else {
            n
        };
        let Some(v) = self.env.get(&self.program.binding(arg)) else {
            return;
        };
        let ids = v.origins.clone();
        self.body.writes.extend(&ids);
        self.body.facts = Default::default();
        for slot in self
            .env
            .values_mut()
            .filter(|s| !s.origins.is_disjoint(&ids))
        {
            slot.current = match self.out.storage.get(&slot.def.start) {
                Some(t) if checked && !slot.current.uncertain() => t.clone(),
                Some(t @ (Int | Num | Bool | Str))
                    if !slot.current.uncertain() && n.kind() != "refgen_expression" =>
                {
                    t.clone()
                }
                _ => Unknown,
            };
        }
    }
}

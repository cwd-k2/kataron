//! A closure captures pads by reference. Store its possible writes separately
//! from the environment in which the closure value is constructed.
use super::*;

impl Check<'_> {
    pub(in crate::check) fn capture_writes(
        &mut self,
        site: Expr<'_>,
        before: &Env,
    ) -> BTreeMap<usize, Ty> {
        let mut writes = BTreeMap::new();
        for (binding, prior) in before {
            if prior.is_implicit() || prior.def.start >= site.span().start {
                continue;
            }
            if let Some(after) = self.env.get(binding).filter(|s| s.def == prior.def)
                && (self.body.flow.writes.contains(&prior.def.start)
                    || self.body.flow.stores.contains(&prior.def.start))
            {
                let stored = self
                    .body
                    .flow
                    .callback_stores
                    .get(&prior.def.start)
                    .cloned()
                    .unwrap_or(Never);
                writes.insert(prior.def.start, after.current.clone().join(stored));
            }
        }
        if !writes.is_empty() {
            self.observe(site, "captured write", &Effects::label("State"));
        }
        writes
    }
    pub(in crate::check) fn callback_changes(
        &self,
        site: Expr<'_>,
    ) -> Option<&BTreeMap<usize, Ty>> {
        if site.kind() == "anonymous_subroutine_expression" {
            return self.body.callback.writes.get(&site.span().start);
        }
        match self
            .env
            .get(&self.program.binding(site))?
            .shape
            .as_deref()?
        {
            relations::Shape::Callback(map) => Some(map),
            _ => None,
        }
    }
    pub(in crate::check) fn invoke_callback(&mut self, site: Expr<'_>) {
        let Some(writes) = self.callback_changes(site).cloned() else {
            return;
        };
        // Callbacks passed to another function may run zero or more times.
        // The caller cannot assume either the old or the new value alone.
        let changed: Vec<_> = self
            .env
            .iter()
            .filter_map(|(k, s)| {
                writes
                    .get(&s.def.start)
                    .map(|t| (k.clone(), merge_values(s.current.clone(), t.clone(), true)))
            })
            .collect();
        for (key, t) in changed {
            self.rebind(&key, None, t);
        }
    }
}

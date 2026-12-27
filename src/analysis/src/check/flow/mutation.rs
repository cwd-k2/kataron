//! Commit a scalar write only after evaluating its inputs. Rebinding a
//! lexical is distinct from modifying a value visible through an argument.
//! A conditional mutation joins the old value even when it has a bound.
use super::*;

pub(in crate::check) enum Mutation {
    Replace(Ty),
    Possible(Ty),
}

impl Check<'_> {
    fn invalidate_slot(&mut self, key: &Binding, name: Option<&str>) {
        if let Some(name) = name {
            self.body.flow.facts.invalidate(name);
        } else {
            self.body.flow.facts = Default::default();
        }
        self.forget(key);
        if let Some(slot) = self.env.get_mut(key) {
            slot.referent = None;
            slot.identity = None;
        }
    }

    pub(in crate::check) fn rebind(&mut self, key: &Binding, name: Option<&str>, value: Ty) {
        self.invalidate_slot(key, name);
        if let Some(slot) = self.env.get_mut(key) {
            self.body.flow.stores.insert(slot.def.start);
            self.body.flow.record_store(slot.def.start, &value);
            slot.current = value;
        }
    }

    pub(in crate::check) fn mutate_slot(
        &mut self,
        site: Expr<'_>,
        key: Binding,
        mutation: Mutation,
        label: &str,
    ) {
        let (value, possible) = match mutation {
            Mutation::Replace(t) => (t, false),
            Mutation::Possible(t) => (t, true),
        };
        if let Some(bound) = self.binding_bound(&key).cloned() {
            self.check_arg(site, &bound, &value, label);
        }
        self.invalidate_slot(&key, Some(site.text()));
        if let Some(slot) = self.env.get_mut(&key) {
            self.body.flow.writes.extend(&slot.origins);
            self.body.flow.stores.insert(slot.def.start);
            self.body.flow.record_store(slot.def.start, &value);
            slot.current = if possible {
                slot.current.clone().join(value)
            } else {
                value
            };
        }
    }
}

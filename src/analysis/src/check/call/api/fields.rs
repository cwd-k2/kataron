//! Field lookup and branch-local evidence shared by direct reads and projections.
use super::*;
impl Check<'_> {
    pub(in crate::check) fn field_key<'s>(&'s self, key: Expr<'s>) -> Option<&'s str> {
        if let Some(literal) = crate::extension::literal(key) {
            return Some(literal);
        }
        let name = key.text().strip_prefix('+')?.trim();
        if !crate::source::identifier(name) {
            return None;
        }
        match self.lookup(name)?.generated.as_ref()? {
            index::Accessor::FieldKey(s) => Some(s),
            _ => None,
        }
    }
    pub(in crate::check) fn field_identity(&self, field: Expr<'_>) -> Option<(usize, String)> {
        let key = self.field_key(field.field("key")?)?;
        Some((self.field_owner(field.first()?)?, key.to_owned()))
    }
    pub(in crate::check::call) fn field_owner(&self, owner: Expr<'_>) -> Option<usize> {
        let id = if owner.kind() == "scalar" {
            self.id_of(owner)?
        } else if self.body.direct_input(owner) == Some(0) {
            self.body.definition?
        } else {
            return None;
        };
        Some(id)
    }
    // The manifest describes the defined branch only. A truth test on
    // arbitrary Perl data cannot establish a callback or an interface.
    pub(in crate::check) fn guard_field(&mut self, cond: Expr<'_>) {
        if cond.kind() == "method_call_expression" {
            self.guard_predicate(cond);
            return;
        }
        let field = match self.standard_input(cond) {
            Some(
                crate::stdlib::Evaluation::ReferenceKind
                | crate::stdlib::Evaluation::Probe { defined: true },
            ) => self.program.instruction(cond).inputs.first().copied(),
            _ => Some(cond),
        };
        let Some(field) = field.filter(|v| v.kind() == "hash_element_expression") else {
            return;
        };
        let Some(id) = self.field_identity(field) else {
            return;
        };
        let Some(owner) = field.first().and_then(|v| self.receiver(v, &Unknown)) else {
            return;
        };
        if let Some(spec) = self
            .lineage(&owner)
            .find_map(|c| self.catalog.guarded_field(c, &id.1))
        {
            self.body
                .flow
                .facts
                .fields
                .insert(id, spec.value(Some(&owner), 0, |_| None));
        }
    }
    // A class predicate can establish presence of a backing field. Do
    // not infer a predicate from a method name, or inherit through an override.
    fn guard_predicate(&mut self, cond: Expr<'_>) {
        let Some(site) = cond.field("invocant") else {
            return;
        };
        let name = cond.get("method");
        if cond
            .field("arguments")
            .is_some_and(|args| !args.list().is_empty())
        {
            return;
        }
        let Some(id) = self.field_owner(site) else {
            return;
        };
        let Some(owner) = self.receiver(site, &Unknown) else {
            return;
        };
        let Some(key) = self.catalog.predicate(&owner, name) else {
            return;
        };
        if self
            .idx
            .get(&qualify(&owner, name))
            .is_some_and(|f| f.annotated)
        {
            return;
        }
        if let Some(spec) = self.catalog.guarded_field(&owner, key) {
            self.body
                .flow
                .facts
                .fields
                .insert((id, key.clone()), spec.value(Some(&owner), 0, |_| None));
        }
    }
    pub(in crate::check::call) fn interface_field(
        &self,
        owner: &str,
        key: &str,
    ) -> Option<&'static String> {
        self.lineage(owner)
            .find_map(|c| self.catalog.field(c, key))
            .or_else(|| self.catalog.field(self.catalog.role(owner)?, key))
    }
    pub(in crate::check) fn field_class(&self, site: Expr<'_>) -> Option<Instance> {
        let base = site.first()?;
        let key = self.field_key(site.field("key")?)?;
        let class = if base.kind() != "container_variable" {
            let owner = self.receiver(base, &Unknown)?;
            self.interface_field(&owner, key)?
        } else {
            let slot = self.env.get(&self.element_binding(site, base))?;
            if !self.body.params.named.contains(&slot.def.start)
                || self.body.flow.writes.contains(&slot.def.start)
            {
                return None;
            }
            self.catalog
                .named(&qualify(&self.pkg, &self.body.routine), key)?
        };
        Some(Instance::Fixed(class.clone()))
    }
}

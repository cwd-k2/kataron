//! Composition supplies methods and constructor inputs, never isa evidence.
//! Use qualified lookups so adding a missing requirement invalidates consumers.
use super::*;
use std::collections::BTreeSet;

#[derive(Default, PartialEq)]
pub(super) struct Role {
    pub is_role: bool,
    pub uses: Vec<String>,
    pub requires: Vec<String>,
}

impl Hierarchy {
    pub(super) fn compose(&mut self) {
        let mut edges = Edges::new();
        for source in self.sources.values() {
            for (owner, spec) in &source.roles {
                if spec.is_role {
                    self.roles.insert(owner.clone());
                }
                if !spec.uses.is_empty() {
                    add(&mut edges, owner, Some(spec.uses.clone()));
                }
                self.requirements
                    .entry(owner.clone())
                    .or_default()
                    .extend(spec.requires.iter().cloned());
            }
        }
        for owner in edges.keys() {
            if let Some(mut order) = order::dfs(owner, &edges) {
                order.remove(0);
                self.composed.insert(owner.clone(), order);
            }
        }
    }
    pub(crate) fn is_role(&self, name: &str) -> bool {
        self.roles.contains(name)
    }

    pub(super) fn providers<'a>(&'a self, class: &'a str) -> impl Iterator<Item = &'a str> {
        std::iter::once(class).chain(
            self.composed
                .get(class)
                .into_iter()
                .flatten()
                .filter(|role| self.is_role(role))
                .map(String::as_str),
        )
    }
    pub(crate) fn members<'a>(&'a self, class: &'a str) -> impl Iterator<Item = &'a str> {
        self.lineage(class).flat_map(|c| self.providers(c))
    }

    pub(crate) fn validate_roles(
        &self,
        owner: &str,
        at: crate::Span,
        idx: &lookup::Lookup<'_>,
        out: &mut Report,
    ) {
        let Some(roles) = self.composed.get(owner) else {
            out.emit(at, "RoleConflict", "cyclic or ambiguous role composition");
            return;
        };
        let mut offered = BTreeSet::new();
        for role in roles {
            if !self.roles.contains(role) {
                out.emit(at.clone(), "Unchecked", format!("unresolved role {role}"));
                continue;
            }
            if !self.is_role(owner) {
                for name in self.requirements.get(role).into_iter().flatten() {
                    if self.resolve(idx, owner, name).is_none() {
                        out.emit(
                            at.clone(),
                            "MissingMethod",
                            format!("{owner} needs {name} required by {role}"),
                        );
                    }
                }
            }
            for name in self.role_methods.get(role).into_iter().flatten() {
                if !offered.insert(name)
                    && !idx.contains_key(&qualify(owner, name))
                    && !idx.contains_key(&MemberKey::Method(owner, name).key())
                {
                    out.emit(
                        at.clone(),
                        "RoleConflict",
                        format!("conflicting implementations of {name} in {owner}"),
                    );
                }
            }
        }
    }
    pub(super) fn index_roles(&mut self, idx: &Index) {
        for name in idx.keys() {
            if let Some((class, method)) = MemberKey::method_parts(name)
                && self.is_role(class)
            {
                self.role_methods
                    .entry(class.to_owned())
                    .or_default()
                    .insert(method.to_owned());
            }
        }
    }

    pub(crate) fn composition_source(&self, path: &str) -> bool {
        self.sources.get(path).is_some_and(|s| !s.roles.is_empty())
    }
}

//! Composition supplies methods and constructor inputs, never isa evidence.
//! Use qualified lookups so adding a missing requirement invalidates consumers.
use super::*;
use std::collections::BTreeSet;

#[derive(Default, PartialEq)]
pub(super) struct Role {
    pub is_role: bool,
    pub uses: Vec<application::Application>,
    pub dynamic: bool,
    pub sites: BTreeMap<usize, (Vec<String>, bool)>,
    pub modifiers: BTreeMap<String, bool>,
    pub requires: Vec<String>,
}

pub(super) type Exports = BTreeMap<String, BTreeSet<(String, String)>>;

impl Hierarchy {
    pub(super) fn compose(&mut self) {
        let mut edges = Edges::new();
        for source in self.sources.values() {
            for (owner, spec) in &source.roles {
                if spec.is_role {
                    self.roles.insert(owner.clone());
                }
                if spec.dynamic {
                    self.dynamic.insert(owner.clone());
                }
                if !spec.modifiers.is_empty() {
                    self.modified.insert(owner.clone(), spec.modifiers.clone());
                }
                if !spec.uses.is_empty() {
                    add(
                        &mut edges,
                        owner,
                        Some(spec.uses.iter().map(|a| a.role.clone()).collect()),
                    );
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
            } else {
                self.cyclic.insert(owner.clone());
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

    pub(super) fn local_modifier(&self, owner: &str, name: &str) -> Option<bool> {
        if self.modified.is_empty() {
            return None;
        }
        self.providers(owner)
            .filter_map(|c| self.modified.get(c)?.get(name).copied())
            .reduce(|a, b| a || b)
    }
    pub(crate) fn modifier_site(
        &self,
        path: &str,
        owner: &str,
        node: Expr<'_>,
    ) -> Option<(Vec<String>, bool)> {
        let spec = self.sources.get(path)?.roles.get(owner)?;
        spec.sites.get(&node.span().start).cloned()
    }

    pub(super) fn declares(&self, class: &str, name: &str) -> bool {
        self.symbols.get(class).is_some_and(|s| s.contains(name))
    }

    pub(crate) fn validate_roles(
        &self,
        owner: &str,
        at: crate::Span,
        idx: &lookup::Lookup<'_>,
        out: &mut Report,
    ) {
        let roles = self.composed.get(owner);
        if self.cyclic.contains(owner) {
            out.emit(
                at.clone(),
                "RoleConflict",
                "cyclic or ambiguous role composition",
            );
            return;
        }
        for role in std::iter::once(owner).chain(roles.into_iter().flatten().map(String::as_str)) {
            idx.read_class(role);
            if self.dynamic.contains(role) {
                out.emit(
                    at.clone(),
                    "Unchecked",
                    format!("unresolved composition or modifier in {role}"),
                );
            }
            if role != owner && !self.roles.contains(role) {
                out.emit(at.clone(), "Unchecked", format!("unresolved role {role}"));
                continue;
            }
            if !self.is_role(owner) {
                for name in self
                    .requirements
                    .get(role)
                    .into_iter()
                    .flatten()
                    .chain(self.modified.get(role).into_iter().flat_map(|m| m.keys()))
                {
                    if self.resolve(idx, owner, name).is_none()
                        && !self.lineage(owner).any(|class| {
                            self.declares(class, name)
                                || self
                                    .exports
                                    .get(class)
                                    .is_some_and(|e| e.contains_key(name))
                        })
                    {
                        out.emit(
                            at.clone(),
                            "MissingMethod",
                            format!("{owner} needs {name} required by {role}"),
                        );
                    }
                }
            }
        }
        for (name, origins) in self.exports.get(owner).into_iter().flatten() {
            if origins.len() > 1
                && !self.declares(owner, name)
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

    pub(super) fn index_roles(&mut self, idx: &Index) {
        let mut own = BTreeMap::<String, Exports>::new();
        for (class, names) in &self.symbols {
            if self.is_role(class) {
                let methods = own.entry(class.clone()).or_default();
                for name in names {
                    methods
                        .entry(name.clone())
                        .or_default()
                        .insert((class.clone(), name.clone()));
                }
            }
        }
        for key in idx.keys() {
            if let Some((class, method)) = MemberKey::method_parts(key)
                && self.is_role(class)
            {
                own.entry(class.into())
                    .or_default()
                    .entry(method.into())
                    .or_default()
                    .insert((class.into(), method.into()));
            }
        }
        // A strict descendant has fewer reachable roles than its consumer.
        let mut order: Vec<_> = self.composed.iter().collect();
        order.sort_by_key(|(_, roles)| roles.len());
        let specs: BTreeMap<_, _> = self.sources.values().flat_map(|s| s.roles.iter()).collect();
        for (owner, _) in order {
            let mut methods = Exports::new();
            for edge in &specs[owner].uses {
                if !self.is_role(&edge.role) {
                    continue;
                }
                let mut provided = self.exports.get(&edge.role).cloned().unwrap_or_default();
                if let Some(local) = own.get(&edge.role) {
                    provided.extend(local.clone());
                }
                for (name, origins) in provided {
                    if let Some(to) = edge.aliases.get(&name) {
                        methods
                            .entry(to.clone())
                            .or_default()
                            .extend(origins.iter().cloned());
                    }
                    if !edge.excluded.contains(&name) {
                        methods.entry(name).or_default().extend(origins);
                    }
                }
            }
            self.exports.insert(owner.clone(), methods);
        }
    }

    pub(crate) fn composition_source(&self, path: &str) -> bool {
        self.sources.get(path).is_some_and(|s| !s.roles.is_empty())
    }
}

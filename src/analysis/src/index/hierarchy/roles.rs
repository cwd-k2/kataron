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
    pub modifiers: BTreeMap<String, Modifier>,
    pub requires: Vec<String>,
}

pub(super) type Exports = BTreeMap<String, BTreeSet<(String, String)>>;

type Applications<'a> = BTreeMap<&'a str, Vec<&'a application::Application>>;

impl Hierarchy {
    pub(super) fn compose(&mut self, idx: &Index) {
        let mut applications = Applications::new();
        for source in self.sources.values() {
            for (owner, spec) in &source.roles {
                if spec.is_role {
                    self.roles.insert(owner.clone());
                }
                if spec.dynamic {
                    self.dynamic.insert(owner.clone());
                }
                if !spec.modifiers.is_empty() {
                    let map = self.modified.entry(owner.clone()).or_default();
                    for (method, kind) in &spec.modifiers {
                        let prior = map.entry(method.clone()).or_default();
                        *prior = (*prior).max(*kind);
                    }
                }
                if !spec.uses.is_empty() {
                    applications.entry(owner).or_default().extend(&spec.uses);
                }
                self.requirements
                    .entry(owner.clone())
                    .or_default()
                    .extend(spec.requires.iter().cloned());
            }
        }
        // Distinct documents can extend one package. Derive both views
        // from the same application edges, keeping transformations local.
        let edges: Edges = applications
            .iter()
            .map(|(&owner, uses)| {
                (
                    owner.to_owned(),
                    Some(uses.iter().map(|a| a.role.clone()).collect()),
                )
            })
            .collect();
        for owner in edges.keys() {
            if let Some(mut order) = order::dfs(owner, &edges) {
                order.remove(0);
                self.composed.insert(owner.clone(), order);
            } else {
                self.cyclic.insert(owner.clone());
            }
        }
        self.exports = self.role_exports(idx, &applications);
    }
    pub(crate) fn is_role(&self, name: &str) -> bool {
        self.roles.contains(name)
    }

    fn contributors<'a>(&'a self, class: &'a str) -> impl Iterator<Item = &'a str> {
        std::iter::once(class).chain(
            self.composed
                .get(class)
                .into_iter()
                .flatten()
                .map(String::as_str),
        )
    }
    pub(super) fn providers<'a>(&'a self, class: &'a str) -> impl Iterator<Item = &'a str> {
        self.contributors(class)
            .filter(move |&p| p == class || self.is_role(p))
    }
    pub(crate) fn members<'a>(&'a self, class: &'a str) -> impl Iterator<Item = &'a str> {
        self.lineage(class).flat_map(|c| self.providers(c))
    }

    pub(super) fn local_modifier(&self, owner: &str, name: &str) -> Modifier {
        if self.cyclic.contains(owner) {
            return Modifier::Unresolved;
        }
        let mut kind = Modifier::Plain;
        for provider in self.contributors(owner) {
            if self.dynamic.contains(provider) || provider != owner && !self.is_role(provider) {
                return Modifier::Unresolved;
            }
            if let Some(value) = self.modified.get(provider).and_then(|m| m.get(name)) {
                kind = kind.max(*value);
            }
        }
        kind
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
        self.symbols
            .get(class)
            .is_some_and(|s| s.contains_key(name))
    }

    pub(crate) fn validate_roles(
        &self,
        owner: &str,
        at: crate::Span,
        idx: &lookup::Lookup<'_>,
        out: &mut Report,
    ) {
        if self.cyclic.contains(owner) {
            out.emit(
                at.clone(),
                "RoleConflict",
                "cyclic or ambiguous role composition",
            );
            return;
        }
        for role in self.contributors(owner) {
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
                && !idx.contains_key(&qualify(owner, name))
                && !idx.contains_key(&MemberKey::Method(owner, name).key())
                && !self.declares(owner, name)
            {
                out.emit(
                    at.clone(),
                    "RoleConflict",
                    format!("conflicting implementations of {name} in {owner}"),
                );
            }
        }
    }

    fn role_exports(
        &self,
        idx: &Index,
        applications: &Applications<'_>,
    ) -> BTreeMap<String, Exports> {
        let mut own = BTreeMap::<String, Exports>::new();
        for (class, names) in &self.symbols {
            if self.is_role(class) {
                let methods = own.entry(class.clone()).or_default();
                for name in names.keys() {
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
        let mut exports = BTreeMap::<String, Exports>::new();
        for (owner, _) in order {
            let mut methods = Exports::new();
            for edge in &applications[owner.as_str()] {
                if !self.is_role(&edge.role) {
                    continue;
                }
                let mut provided = exports.get(&edge.role).cloned().unwrap_or_default();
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
            exports.insert(owner.clone(), methods);
        }
        exports
    }

    pub(crate) fn composition_source(&self, path: &str) -> bool {
        self.sources.get(path).is_some_and(|s| !s.roles.is_empty())
    }
}

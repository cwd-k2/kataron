//! In-memory documents, semantic dependencies and incremental analysis.
mod bindings;
mod checked;
pub use crate::index::Annotations;
pub use checked::{Checked, Routine};
mod dependencies;
mod inference;
mod interfaces;
pub use crate::extension::validate_interface;
mod shared;
mod update;
use crate::{
    Document, Reports, check, extension,
    index::{self, Index},
    source::is_interface,
};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Default, Clone)]
pub struct Workspace {
    pub docs: BTreeMap<String, Document>,
    rules: Arc<crate::rules::Rules>,
    compiled: Arc<crate::ir::Compiled>,
}
fn same_source(a: &Document, b: &Document) -> bool {
    a.same_revision(b) || a.recoded() == b.recoded() && a.text == b.text
}

impl Workspace {
    pub fn load_perl_ops(&mut self, json: &[u8]) -> Result<(), String> {
        self.compiled = Arc::new(crate::ir::Compiled::parse(json)?);
        Ok(())
    }
    pub fn set_rules(&mut self, rules: crate::rules::Rules) {
        self.rules = Arc::new(rules);
    }
    pub fn insert(&mut self, path: &str, text: String) {
        if self
            .docs
            .get(path)
            .is_some_and(|doc| !doc.recoded() && doc.text == text)
        {
            return;
        }
        self.docs.insert(path.into(), Document::new(text));
    }
    pub fn analyze(&self) -> Reports {
        self.analyze_with(|_| ()).0
    }
    /// Inspect the solved program before its borrowed syntax and scopes expire.
    /// Keep the output independent of the incremental snapshot.
    pub fn analyze_with<T>(&self, inspect: impl FnOnce(&Checked<'_>) -> T) -> (Reports, T) {
        self.solve(None, None, None, inspect)
    }
    pub fn snapshot(&self) -> Snapshot {
        let mut state = Snapshot::default();
        state.reports = self.solve(None, Some(&mut state), None, |_| ()).0;
        state
    }
    pub fn verify_sources(&self, proofs: &crate::Certificates) -> Result<Reports, String> {
        if !self.docs.keys().eq(proofs.keys()) {
            return Err("proofs cover different source files".into());
        }
        Ok(self.solve(Some(proofs), None, None, |_| ()).0)
    }
    fn solve<T>(
        &self,
        supplied: Option<&crate::Certificates>,
        mut incremental: Option<&mut Snapshot>,
        mut previous: Option<Snapshot>,
        inspect: impl FnOnce(&Checked<'_>) -> T,
    ) -> (Reports, T) {
        let mut reports = Reports::new();
        let validated = interfaces::validated(&self.docs, &mut reports, previous.as_mut());
        let docs = validated.as_ref();
        let ((libraries, mut bindings), local) = bindings::prepare(docs, &self.rules, &mut reports);
        let rules = local.as_ref().unwrap_or(&self.rules);
        let mut idx = Index::new();
        let mut contracts = Index::new();
        let mut types = BTreeMap::new();
        for (path, doc) in docs {
            let out = reports.entry(path.clone()).or_default();
            let interface = is_interface(path);
            let target = if interface { &mut contracts } else { &mut idx };
            let cached = previous.as_mut().and_then(|p| p.interfaces.remove(path));
            let scope = index::link(
                (path, doc.root()),
                target,
                out,
                bindings.remove(path).unwrap(),
                cached,
                &libraries.layouts,
                rules,
            );
            if interface
                && doc.same_revision(&self.docs[path])
                && let Some(state) = incremental.as_mut()
            {
                state
                    .interfaces
                    .insert(path.clone(), scope.explicit.clone());
            }
            types.insert(path.as_str(), scope);
        }
        let paired = index::interfaces::attach(&mut idx, contracts, &mut reports);
        let defaults = Arc::new(index::imports::workspace_defaults(docs, |name| {
            idx.contains_key(name)
        }));
        let hierarchy = Arc::new(index::hierarchy::Hierarchy::collect(docs, &idx));
        for scope in types.values_mut() {
            scope.hierarchy = hierarchy.clone();
            scope.defaults = defaults.clone()
        }
        let mut dependencies = dependencies::Graph::default();
        let mut reuse = previous.and_then(|prev| {
            let keys = prev.changed_keys(rules, &defaults, &hierarchy, &libraries)?;
            Some((prev, keys))
        });
        if let Some((prev, keys)) = &mut reuse {
            let dirty = prev.shared_changes(&self.docs, &idx, &reports, keys);
            types.retain(|path, _| dirty.contains(*path));
            reports.retain(|path, fresh| {
                if dirty.contains(path) {
                    return true;
                }
                // Completion sees every qualified export even in an
                // unchanged consumer. Its body only reads a subset.
                let prior = prev.reports.get_mut(path).unwrap();
                prior.package_types = std::mem::take(&mut fresh.package_types);
                false
            });
            dependencies = std::mem::take(&mut prev.dependencies);
            for path in &dirty {
                dependencies.remove(path);
            }
            let inputs = prev.solver_inputs(&idx, &dirty);
            if let Some(state) = incremental.as_mut() {
                state.declared = std::mem::replace(&mut idx, inputs);
            } else {
                idx = inputs;
            }
        } else if let Some(state) = incremental.as_mut() {
            state.declared = idx.clone();
        }
        let programs: BTreeMap<_, _> = types
            .iter()
            .map(|(&path, scope)| {
                (
                    path,
                    crate::ir::Program::lower(&scope.sites, path, &self.compiled),
                )
            })
            .collect();
        let batch = inference::Batch {
            docs,
            scopes: types,
            programs,
        };
        batch.solve(&mut idx, &mut dependencies, &mut reports, supplied);
        if let Some((prev, _)) = reuse {
            reports.extend(prev.reports.into_iter().filter(|(path, _)| {
                docs.contains_key(path) && !batch.scopes.contains_key(path.as_str())
            }));
        }
        let result = inspect(&Checked {
            libraries: &libraries,
            // Diagnostic spans refer to the original buffers, including rejected interfaces.
            docs: &self.docs,
            reports: &reports,
            resolved: &idx,
            batch: &batch,
        });
        if let Some(state) = incremental {
            state.dependencies = dependencies;
            state.hierarchy = hierarchy;
            state.rechecked = batch.scopes.keys().map(|p| (*p).to_owned()).collect();
            state.defaults = defaults;
            state.inputs = self.clone();
            state.source_rules = local.map(Arc::new);
            state.global_files = docs
                .iter()
                .filter(|(p, d)| paired.contains(*p) || global_declarations(d))
                .map(|(p, _)| p.clone())
                .collect();
            state.library_files = docs
                .iter()
                .filter_map(|(p, d)| {
                    extension::library(d.root()).map(|name| (p.clone(), name.into()))
                })
                .collect();
            state.libraries = libraries;
            state.resolved = idx;
        }
        (reports, result)
    }
}

// Source rules, package contracts and unscoped declarations can
// contribute definitions outside the exporting package.
fn global_declarations(doc: &Document) -> bool {
    doc.root().contracts().is_some_and(|c| {
        !c.terms.is_empty()
            && (extension::library(doc.root()).is_none()
                || c.terms.values().any(|(_, text, _)| {
                    text.starts_with("impl") || index::classes::is_contract(text)
                }))
    })
}

/// Immutable declarations and inferred exports are different invalidation keys.
/// Body edits that change neither can reuse every other file's diagnostics.
#[derive(Default)]
pub struct Snapshot {
    dependencies: dependencies::Graph,
    rechecked: std::collections::BTreeSet<String>,
    hierarchy: Arc<index::hierarchy::Hierarchy>,
    defaults: Arc<BTreeMap<String, Vec<String>>>,
    inputs: Workspace,
    interfaces: BTreeMap<String, Arc<index::Explicit>>,
    source_rules: Option<Arc<crate::rules::Rules>>,
    global_files: std::collections::BTreeSet<String>,
    library_files: BTreeMap<String, String>,
    libraries: extension::Libraries,
    declared: Index,
    resolved: Index,
    reports: Reports,
}

impl Snapshot {
    pub fn workspace(&self) -> &Workspace {
        &self.inputs
    }
    pub fn reports(&self) -> &Reports {
        &self.reports
    }
    pub fn rechecked(&self) -> &std::collections::BTreeSet<String> {
        &self.rechecked
    }
}

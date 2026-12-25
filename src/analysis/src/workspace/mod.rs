mod dependencies;
mod inference;
mod interfaces;
mod load;
mod perl_path;
mod providers;
mod update;
use crate::{
    Document, Reports, check, extension,
    index::{self, Index},
    source::is_interface,
};
pub use perl_path::{PerlPath, interface_package, provider_imports};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

#[derive(Default)]
pub struct Workspace {
    pub docs: BTreeMap<String, Document>,
    pub(crate) rules: Arc<crate::rules::Rules>,
    compiled: crate::ir::Compiled,
}
impl Workspace {
    pub fn load_perl_ops(&mut self, json: &[u8]) -> Result<(), String> {
        self.compiled = crate::ir::Compiled::parse(json)?;
        Ok(())
    }
    pub fn set_rules(&mut self, rules: crate::rules::Rules) {
        self.rules = Arc::new(rules);
    }
    pub fn insert(&mut self, path: &str, text: String) {
        self.docs.insert(path.into(), Document::new(text));
    }
    pub fn analyze(&self) -> Reports {
        self.snapshot().reports
    }
    pub fn analyze_runtime(&self) -> (Reports, Vec<crate::RuntimeProof>) {
        let (snapshot, proofs) = self.runtime_snapshot();
        (snapshot.reports, proofs)
    }
    pub(crate) fn runtime_snapshot(&self) -> (Snapshot, Vec<crate::RuntimeProof>) {
        let mut proofs = vec![];
        let snapshot = self.build(None, Some(&mut proofs));
        (snapshot, proofs)
    }
    pub fn snapshot(&self) -> Snapshot {
        self.build(None, None)
    }
    pub fn verify_sources(&self, proofs: &crate::Certificates) -> Result<Reports, String> {
        if !self.docs.keys().eq(proofs.keys()) {
            return Err("proofs cover different source files".into());
        }
        Ok(self.build(Some(proofs), None).reports)
    }
    fn build(
        &self,
        supplied: Option<&crate::Certificates>,
        output: Option<&mut Vec<crate::RuntimeProof>>,
    ) -> Snapshot {
        let mut reports = Reports::new();
        let validated = interfaces::validated(&self.docs, &mut reports);
        let docs = validated.as_ref();
        let local = self.rules.with_source(docs, &mut reports);
        let rules = local.as_ref().unwrap_or(&self.rules);
        let libraries = extension::exports(docs, rules);
        let mut idx = Index::new();
        let mut contracts = Index::new();
        let mut types = BTreeMap::new();
        for (path, doc) in docs {
            let out = reports.entry(path.clone()).or_default();
            let target = if is_interface(path) {
                &mut contracts
            } else {
                &mut idx
            };
            types.insert(
                path,
                index::collect(path, doc.root(), target, out, &libraries, rules),
            );
        }
        let paired = index::interfaces::attach(&mut idx, contracts, &mut reports);
        let defaults = Arc::new(index::imports::workspace_defaults(docs, &idx));
        let hierarchy = Arc::new(index::hierarchy::Hierarchy::collect(docs));
        for scope in types.values_mut() {
            scope.hierarchy = hierarchy.clone();
            scope.defaults = defaults.clone()
        }
        let programs: BTreeMap<_, _> = docs
            .iter()
            .map(|(path, doc)| {
                (
                    path,
                    crate::ir::Program::lower(doc.root(), path, &self.compiled),
                )
            })
            .collect();
        let declared = idx.clone();
        let mut dependencies = dependencies::Graph::default();
        let batch = inference::Batch {
            docs,
            scopes: types,
            programs,
        };
        batch.solve(&mut idx, &mut dependencies, &mut reports, supplied);
        if let Some(output) = output {
            *output = crate::runtime::collect(docs, &reports, &idx, &batch.programs);
        }
        Snapshot {
            dependencies,
            hierarchy,
            rechecked: docs.keys().cloned().collect(),
            defaults,
            rules: self.rules.clone(),
            source_rules: local.is_some(),
            global_files: docs
                .iter()
                .filter(|(p, d)| paired.contains(*p) || global_declarations(d))
                .map(|(p, _)| p.clone())
                .collect(),
            library_files: docs
                .iter()
                .filter_map(|(p, d)| {
                    extension::library(d.root()).map(|name| (p.clone(), name.into()))
                })
                .collect(),
            libraries,
            declared,
            resolved: idx,
            reports,
        }
    }
}

// Source rules, generated constructors and unscoped declarations can
// contribute definitions outside the exporting package.
fn global_declarations(doc: &Document) -> bool {
    doc.root().contracts().is_some_and(|c| {
        !c.terms.is_empty()
            && (extension::library(doc.root()).is_none()
                || c.terms
                    .values()
                    .any(|(_, text, _)| text.starts_with("impl") || text.starts_with("data")))
    })
}

/// Immutable declarations and inferred exports are different invalidation keys.
/// Body edits that change neither can reuse every other file's diagnostics.
#[derive(Default)]
pub struct Snapshot {
    dependencies: dependencies::Graph,
    pub rechecked: std::collections::BTreeSet<String>,
    hierarchy: Arc<index::hierarchy::Hierarchy>,
    defaults: Arc<BTreeMap<String, Vec<String>>>,
    pub(crate) rules: Arc<crate::rules::Rules>,
    source_rules: bool,
    global_files: std::collections::BTreeSet<String>,
    library_files: BTreeMap<String, String>,
    pub(crate) libraries: extension::Libraries,
    declared: Index,
    pub(crate) resolved: Index,
    pub reports: Reports,
}
pub fn default_root() -> PathBuf {
    ".".into()
}

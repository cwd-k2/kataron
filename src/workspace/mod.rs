mod dependencies;
mod inference;
mod update;
use crate::{
    Document, Reports, check, extension,
    index::{self, Index},
};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};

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
    pub fn load(&mut self, path: &Path) -> io::Result<()> {
        let path = path.canonicalize()?;
        if path.is_dir() {
            for entry in fs::read_dir(path)? {
                let entry = entry?;
                let p = entry.path();
                if entry.file_type()?.is_symlink()
                    || entry.file_name().to_string_lossy().starts_with('.')
                {
                    continue;
                }
                if p.is_dir() {
                    if !matches!(
                        entry.file_name().to_str(),
                        Some("target" | "node_modules" | "local" | "blib" | "vendor")
                    ) {
                        self.load(&p)?
                    }
                } else if matches!(
                    p.extension().and_then(|s| s.to_str()),
                    Some("pl" | "pm" | "t")
                ) && p.is_file()
                {
                    self.load(&p)?
                }
            }
        } else {
            let doc = Document::read(&path)?;
            self.docs.insert(path.to_string_lossy().into_owned(), doc);
        }
        Ok(())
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
        let local = self.rules.with_source(&self.docs, &mut reports);
        let rules = local.as_ref().unwrap_or(&self.rules);
        let libraries = extension::exports(&self.docs, rules);
        let mut idx = Index::new();
        let mut types = BTreeMap::new();
        for (path, doc) in &self.docs {
            let out = reports.entry(path.clone()).or_default();
            types.insert(
                path,
                index::collect(path, doc.root(), &mut idx, out, &libraries, rules),
            );
        }
        let defaults: BTreeMap<_, _> = self
            .docs
            .values()
            .flat_map(|doc| index::imports::defaults(doc.root(), &idx))
            .collect();
        let defaults = Arc::new(defaults);
        let hierarchy = Arc::new(index::hierarchy::Hierarchy::collect(&self.docs));
        for scope in types.values_mut() {
            scope.hierarchy = hierarchy.clone();
            scope.defaults = defaults.clone()
        }
        let programs: BTreeMap<_, _> = self
            .docs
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
            docs: &self.docs,
            scopes: types,
            programs,
        };
        batch.solve(&mut idx, &mut dependencies, &mut reports, supplied);
        if let Some(output) = output {
            *output = crate::runtime::collect(&self.docs, &reports, &idx, &batch.programs);
        }
        Snapshot {
            dependencies,
            hierarchy,
            rechecked: self.docs.keys().cloned().collect(),
            defaults,
            rules: self.rules.clone(),
            source_rules: local.is_some(),
            global_files: self
                .docs
                .iter()
                .filter(|(_, d)| global_declarations(d))
                .map(|(p, _)| p.clone())
                .collect(),
            library_files: self
                .docs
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

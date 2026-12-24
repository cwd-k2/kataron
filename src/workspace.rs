mod dependencies;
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
        for scope in types.values_mut() {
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
        // Propagate through forward and recursive calls. A provisional
        // empty row must never survive an unfinished inference pass.
        let limit = idx.len().clamp(2, 256);
        // One extra bounded round lets callers see widened recursive results.
        for pass in 0..=2 * limit {
            let mut changed = false;
            for (path, doc) in &self.docs {
                let updates = check::file(
                    path,
                    doc.root(),
                    &types[path],
                    &programs[path],
                    &idx,
                    &mut Default::default(),
                );
                for (k, mut v) in updates {
                    // Acyclic dependencies have had a full pass per symbol.
                    // Stop retaining still-changing results, even on projects
                    // too small to hit the structural budget first.
                    if pass == limit && idx.get(&k).is_some_and(|f| f.sig.ret != v.sig.ret) {
                        v.widened = true;
                        v.sig.ret = crate::types::Ty::Unknown;
                    }
                    if idx.get(&k) != Some(&v) {
                        idx.insert(k, v);
                        changed = true
                    }
                }
            }
            if !changed {
                break;
            }
            if pass == 2 * limit {
                for f in idx.values_mut().filter(|f| !f.explicit_effects) {
                    f.sig.effects = None;
                }
                for r in reports.values_mut() {
                    r.emit(0..0, "Unchecked", "inference did not converge");
                }
            }
        }
        for (path, doc) in &self.docs {
            let out = reports.get_mut(path).unwrap();
            check::file(path, doc.root(), &types[path], &programs[path], &idx, out);
            index::imports::links(path, doc, &idx, out);
            out.compiled = programs[path].compiled.clone();
            out.finish(rules, supplied.map(|files| files[path].as_slice()));
            out.issues.sort_by_key(|d| d.span.start);
            out.issues.dedup();
        }
        index::infer::check_cycles(&self.docs, &idx, &mut reports);
        if let Some(output) = output {
            *output = crate::runtime::collect(&self.docs, &reports, &idx, &programs);
        }
        Snapshot {
            dependencies: dependencies::collect(self),
            rechecked: self.docs.keys().cloned().collect(),
            defaults,
            rules: self.rules.clone(),
            source_rules: local.is_some(),
            library_files: self
                .docs
                .iter()
                .filter(|(_, d)| extension::library(d.root()).is_some())
                .map(|(p, _)| p.clone())
                .collect(),
            libraries,
            declared,
            resolved: idx,
            reports,
        }
    }
}

/// Immutable declarations and inferred exports are different invalidation keys.
/// Body edits that change neither can reuse every other file's diagnostics.
#[derive(Default)]
pub struct Snapshot {
    dependencies: dependencies::Graph,
    pub rechecked: std::collections::BTreeSet<String>,
    defaults: Arc<BTreeMap<String, Vec<String>>>,
    pub(crate) rules: Arc<crate::rules::Rules>,
    source_rules: bool,
    library_files: std::collections::BTreeSet<String>,
    pub(crate) libraries: extension::Libraries,
    declared: Index,
    pub(crate) resolved: Index,
    pub reports: Reports,
}
impl Snapshot {
    pub fn update(&mut self, ws: &Workspace, changed: &str) -> bool {
        if !self.source_rules
            && Arc::ptr_eq(&self.rules, &ws.rules)
            && self.reports.contains_key(changed)
            && ws.docs.contains_key(changed)
            && !self.reports.values().any(|r| {
                r.issues.iter().any(|d| {
                    matches!(d.code, "DuplicateDefinition" | "InferenceCycle")
                        || d.message.starts_with("recursive inference")
                })
            })
        {
            let doc = &ws.docs[changed];
            if doc
                .root()
                .declaration_candidates()
                .iter()
                .any(|n| n.declaration())
                || extension::library(doc.root()).is_some()
                || self.library_files.contains(changed)
            {
                self.refresh(ws, changed);
                return false;
            }
            let mut report = crate::Report::default();
            let mut local = Index::new();
            let mut names = index::collect(
                changed,
                doc.root(),
                &mut local,
                &mut report,
                &self.libraries,
                &ws.rules,
            );
            let old: Index = self
                .declared
                .iter()
                .filter(|(_, f)| f.def.file == changed)
                .map(|(k, f)| (k.clone(), f.clone()))
                .collect();
            let defaults: BTreeMap<_, _> = ws
                .docs
                .values()
                .flat_map(|d| index::imports::defaults(d.root(), &self.resolved))
                .collect();
            // A previous body may have imposed constraints on its inputs.
            // Rebuild from declarations so removing a use can remove its bound.
            // A recursive call can also reintroduce the previous body's
            // effect row after the last effectful operation was deleted.
            let needs_fresh_inference = old.iter().any(|(k, f)| {
                self.resolved.get(k).is_some_and(|s| {
                    s.widened
                        || s.sig.args != f.sig.args
                        || !f.explicit_effects && s.sig.effects != f.sig.effects
                })
            });
            if old == local && defaults == *self.defaults && !needs_fresh_inference {
                names.defaults = self.defaults.clone();
                let program = crate::ir::Program::lower(doc.root(), changed, &ws.compiled);
                let updates = check::file(
                    changed,
                    doc.root(),
                    &names,
                    &program,
                    &self.resolved,
                    &mut report,
                );
                report.compiled = program.compiled;
                // A new call edge can close an inference cycle even when
                // seeding the body with its old result appears to converge.
                let called = |r: &crate::Report| {
                    r.symbols
                        .iter()
                        .filter(|s| !s.declaration && matches!(s.ty, crate::types::Ty::Fn(_)))
                        .map(|s| (s.def.file.clone(), s.def.span.start, s.span.start))
                        .collect::<Vec<_>>()
                };
                if (old.is_empty() || called(&report) == called(&self.reports[changed]))
                    && updates
                        .iter()
                        .all(|(name, f)| self.resolved.get(name) == Some(f))
                {
                    index::imports::links(changed, doc, &self.resolved, &mut report);
                    report.finish(&self.rules, None);
                    report.issues.sort_by_key(|d| d.span.start);
                    report.issues.dedup();
                    self.dependencies
                        .insert(changed.to_string(), dependencies::Facts::read(doc));
                    self.rechecked = std::collections::BTreeSet::from([changed.to_owned()]);
                    self.reports.insert(changed.into(), report);
                    return true;
                }
            }
        }
        self.refresh(ws, changed);
        false
    }
}
pub fn default_root() -> PathBuf {
    ".".into()
}

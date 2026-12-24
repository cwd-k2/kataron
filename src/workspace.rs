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
    rules: Arc<crate::rules::Rules>,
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
            let text = fs::read_to_string(&path)?;
            self.insert(&path.to_string_lossy(), text)
        }
        Ok(())
    }
    pub fn analyze(&self) -> Reports {
        self.snapshot().reports
    }
    pub fn analyze_runtime(&self) -> (Reports, Vec<crate::RuntimeProof>) {
        let mut proofs = vec![];
        let snapshot = self.build(None, Some(&mut proofs));
        (snapshot.reports, proofs)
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
        // Resolve forward calls without relying on file order. Cycles stay unchecked.
        for _ in 0..=idx.len().min(12) {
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
                for (k, v) in updates {
                    if idx.get(&k) != Some(&v) {
                        idx.insert(k, v);
                        changed = true
                    }
                }
            }
            if !changed {
                break;
            }
        }
        for (path, doc) in &self.docs {
            let out = reports.get_mut(path).unwrap();
            check::file(path, doc.root(), &types[path], &programs[path], &idx, out);
            out.compiled = programs[path].compiled.clone();
            out.finish(rules, supplied.map(|files| files[path].as_slice()));
            out.issues.sort_by_key(|d| d.span.start);
            out.issues.dedup();
        }
        if let Some(output) = output {
            *output = crate::runtime::collect(&self.docs, &reports, &idx, &programs);
        }
        Snapshot {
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
    rules: Arc<crate::rules::Rules>,
    source_rules: bool,
    library_files: std::collections::BTreeSet<String>,
    libraries: extension::Libraries,
    declared: Index,
    resolved: Index,
    pub reports: Reports,
}
impl Snapshot {
    pub fn update(&mut self, ws: &Workspace, changed: &str) -> bool {
        if !self.source_rules
            && Arc::ptr_eq(&self.rules, &ws.rules)
            && self.reports.contains_key(changed)
            && ws.docs.contains_key(changed)
            && !self
                .reports
                .values()
                .any(|r| r.issues.iter().any(|d| d.code == "DuplicateDefinition"))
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
                *self = ws.snapshot();
                return false;
            }
            let mut report = crate::Report::default();
            let mut local = Index::new();
            let names = index::collect(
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
            if old == local {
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
                if updates
                    .iter()
                    .all(|(name, f)| self.resolved.get(name) == Some(f))
                {
                    report.finish(&self.rules, None);
                    report.issues.sort_by_key(|d| d.span.start);
                    report.issues.dedup();
                    self.reports.insert(changed.into(), report);
                    return true;
                }
            }
        }
        *self = ws.snapshot();
        false
    }
}
pub fn default_root() -> PathBuf {
    if Path::new("lib").is_dir() {
        "lib".into()
    } else {
        ".".into()
    }
}

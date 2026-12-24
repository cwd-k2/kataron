//! Conservative file dependencies. Index potential reads as well as resolved
//! symbols, so adding a formerly missing provider invalidates its callers.
//! Include the old and new interfaces when a declaration moves/disappears.
use super::*;
use std::collections::BTreeSet;
pub(super) type Graph = BTreeMap<String, Facts>;
#[derive(Default)]
pub(super) struct Facts {
    exports: BTreeSet<String>,
    reads: BTreeSet<String>,
    packages: BTreeSet<String>,
    global: bool,
}
impl Facts {
    pub(super) fn read(doc: &Document) -> Self {
        let mut f = Self::default();
        let root = doc.root();
        for n in root.children() {
            if n.kind() == "package_statement" {
                f.packages.insert(n.get("name").to_owned());
            }
        }
        f.reads.extend(
            doc.text
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
        );
        for name in &f.packages {
            f.exports
                .insert(name.rsplit("::").next().unwrap().to_string());
        }
        for (_, n) in index::declarations(root) {
            if let Some(name) = n.field("name") {
                f.exports
                    .insert(name.text().rsplit("::").next().unwrap().to_owned());
            } else if let Some((_, text, _)) =
                n.contracts().and_then(|c| c.terms.get(&n.span().start))
            {
                if text.starts_with("impl") {
                    f.global = true
                }
                // Type aliases cross file boundaries via the package name.
                // A data declaration also contributes bare constructors.
                if text.starts_with("data") {
                    f.exports.extend(
                        text.split(|c: char| !c.is_alphanumeric() && c != '_')
                            .filter(|s| s.starts_with(char::is_uppercase))
                            .map(String::from),
                    );
                }
            } else {
                f.global = true
            }
        }
        f
    }
}
pub(super) fn collect(ws: &Workspace) -> Graph {
    ws.docs
        .iter()
        .map(|(f, d)| (f.clone(), Facts::read(d)))
        .collect()
}
impl Snapshot {
    pub(super) fn refresh(&mut self, ws: &Workspace, changed: &str) {
        if self.source_rules
            || !Arc::ptr_eq(&ws.rules, &self.rules)
            || !ws.compiled.is_empty()
            || self.dependencies.values().any(|f| f.global)
            || self
                .reports
                .values()
                .any(|r| r.issues.iter().any(|d| d.code == "DuplicateDefinition"))
        {
            *self = ws.snapshot();
            return;
        }
        let next = ws.docs.get(changed).map(Facts::read);
        if next.as_ref().is_some_and(|f| f.global) {
            *self = ws.snapshot();
            return;
        }
        let all = self
            .dependencies
            .iter()
            .map(|(p, f)| (p.as_str(), f))
            .chain(next.iter().map(|f| (changed, f)))
            .collect::<Vec<_>>();
        let mut providers = BTreeMap::<&str, Vec<&str>>::new();
        for (p, f) in &all {
            for name in &f.exports {
                providers.entry(name).or_default().push(p)
            }
        }
        let mut graph = BTreeMap::<&str, BTreeSet<&str>>::new();
        for &(p, f) in &all {
            for key in &f.reads {
                if let Some(paths) = providers.get(key.as_str()) {
                    for &q in paths {
                        if p != q {
                            graph.entry(p).or_default().insert(q);
                            graph.entry(q).or_default().insert(p);
                        }
                    }
                }
            }
        }
        let mut affected = BTreeSet::new();
        let mut todo = vec![changed];
        while let Some(p) = todo.pop() {
            if affected.insert(p.to_owned()) {
                if let Some(neighbors) = graph.get(p) {
                    todo.extend(neighbors)
                }
            }
        }
        if affected.len() >= ws.docs.len() {
            *self = ws.snapshot();
            return;
        }
        let packages = all
            .iter()
            .filter(|(p, _)| affected.contains(*p))
            .flat_map(|(_, f)| f.packages.iter().cloned())
            .collect::<BTreeSet<_>>();
        let mut local = Workspace {
            rules: ws.rules.clone(),
            ..Default::default()
        };
        for file in &affected {
            if let Some(doc) = ws.docs.get(file) {
                local.docs.insert(file.clone(), doc.clone());
            }
        }
        let mut updated = local.snapshot();
        if updated.source_rules {
            *self = ws.snapshot();
            return;
        }
        self.declared.retain(|_, f| !affected.contains(&f.def.file));
        self.resolved.retain(|_, f| !affected.contains(&f.def.file));
        self.declared.append(&mut updated.declared);
        self.resolved.append(&mut updated.resolved);
        self.library_files.retain(|p| !affected.contains(p));
        self.library_files.extend(updated.library_files);
        for p in &affected {
            self.dependencies.remove(p);
            self.reports.remove(p);
        }
        self.dependencies.append(&mut updated.dependencies);
        self.reports.append(&mut updated.reports);
        let defaults = Arc::make_mut(&mut self.defaults);
        for name in packages {
            self.libraries.remove(&name);
            defaults.remove(&name);
        }
        self.libraries.append(&mut updated.libraries);
        defaults.extend(updated.defaults.iter().map(|(k, v)| (k.clone(), v.clone())));
        self.rechecked = affected;
    }
}

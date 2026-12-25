//! Refresh a changed provider and its transitive callers from declarations.
//! Unaffected definitions are read-only inputs to the shared solver.
use super::*;
use std::collections::BTreeSet;

impl Snapshot {
    pub fn update(&mut self, ws: &Workspace, changed: &str) -> bool {
        if self.global_change(ws, changed) {
            *self = ws.snapshot();
            return false;
        }
        let mut next = Index::new();
        if let Some(doc) = ws.docs.get(changed) {
            index::collect(
                changed,
                doc.root(),
                &mut next,
                &mut Default::default(),
                &self.libraries,
                &ws.rules,
            );
        }
        // A new provider can introduce a collision in a previously clean file.
        if next
            .keys()
            .any(|k| self.declared.get(k).is_some_and(|f| f.def.file != changed))
        {
            *self = ws.snapshot();
            return false;
        }
        let old: Index = self
            .declared
            .iter()
            .filter(|(_, v)| v.def.file == changed)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let provider = self.library_files.contains_key(changed);
        if (provider || !old.keys().eq(next.keys()))
            && (!self.defaults.is_empty()
                || ws
                    .docs
                    .get(changed)
                    .is_some_and(|doc| doc.text.contains("Exporter")))
        {
            // A new function can make a previously empty default import live.
            let mut declared = self.declared.clone();
            declared.retain(|_, f| f.def.file != changed);
            declared.extend(next.clone());
            let exports = index::imports::workspace_defaults(&ws.docs, &declared);
            if exports != *self.defaults {
                *self = ws.snapshot();
                return false;
            }
        }
        let affected =
            self.dependencies
                .affected(changed, &self.declared, &next, &self.library_files);
        // An indirect dependency can bring a paired source or its .pt
        // back into the batch. Relink both sides before checking the body.
        if affected
            .iter()
            .any(|p| is_interface(p) || self.global_files.contains(p))
            || self
                .reports
                .values()
                .any(|r| !r.conflicts.is_disjoint(&affected))
        {
            *self = ws.snapshot();
            return false;
        }
        if !provider && old == next && ws.docs.contains_key(changed) {
            let before: Index = old
                .keys()
                .map(|k| (k.clone(), self.resolved[k].clone()))
                .collect();
            self.recheck(ws, BTreeSet::from([changed.to_owned()]));
            if affected.len() == 1 {
                return true;
            }
            // An edge to a downstream file can close a cycle. In that case
            // the local result is provisional even when its type looks stable.
            if before
                .iter()
                .all(|(name, f)| self.resolved.get(name) == Some(f))
                && !self.declared.iter().any(|(name, f)| {
                    f.def.file != changed
                        && affected.contains(&f.def.file)
                        && self.dependencies.readers(name).any(|p| p == changed)
                })
            {
                return true;
            }
        }
        self.recheck(ws, affected);
        false
    }
    fn global_change(&self, ws: &Workspace, changed: &str) -> bool {
        is_interface(changed)
            || self.source_rules
            || !Arc::ptr_eq(&self.rules, &ws.rules)
            || !ws.compiled.is_empty()
            || self.hierarchy.changed(changed, ws.docs.get(changed))
            || self.global_files.contains(changed)
            || ws.docs.get(changed).is_some_and(global_declarations)
            || self.library_files.get(changed).map(String::as_str)
                != ws
                    .docs
                    .get(changed)
                    .and_then(|doc| extension::library(doc.root()))
            || self.library_files.get(changed).is_some_and(|module| {
                self.library_files
                    .iter()
                    .any(|(p, m)| p != changed && m == module)
            })
            || self.reports.values().any(|r| {
                r.issues.iter().any(|d| {
                    d.code == "DuplicateDefinition" && r.conflicts.is_empty()
                        || d.message == "inference did not converge"
                })
            })
    }
    fn recheck(&mut self, ws: &Workspace, files: BTreeSet<String>) {
        self.declared.retain(|_, f| !files.contains(&f.def.file));
        self.resolved.retain(|_, f| !files.contains(&f.def.file));
        let mut reports = Reports::new();
        let mut scopes = BTreeMap::new();
        let mut programs = BTreeMap::new();
        let mut declarations = Index::new();
        for module in files.iter().filter_map(|p| self.library_files.get(p)) {
            self.libraries.remove(module);
        }
        extension::populate(
            &mut self.libraries,
            files.iter().filter_map(|p| ws.docs.get_key_value(p)),
            &ws.rules,
        );
        for path in &files {
            self.dependencies.remove(path);
            self.reports.remove(path);
            let Some(doc) = ws.docs.get(path) else {
                continue;
            };
            let out = reports.entry(path.clone()).or_default();
            let mut scope = index::collect(
                path,
                doc.root(),
                &mut declarations,
                out,
                &self.libraries,
                &ws.rules,
            );
            scope.hierarchy = self.hierarchy.clone();
            scope.defaults = self.defaults.clone();
            scopes.insert(path.as_str(), scope);
            programs.insert(
                path.as_str(),
                crate::ir::Program::lower(doc.root(), path, &ws.compiled),
            );
        }
        self.declared.extend(declarations.clone());
        self.resolved.extend(declarations);
        inference::Batch {
            docs: &ws.docs,
            scopes,
            programs,
        }
        .solve(
            &mut self.resolved,
            &mut self.dependencies,
            &mut reports,
            None,
        );
        self.reports.append(&mut reports);
        self.rechecked = files;
    }
}

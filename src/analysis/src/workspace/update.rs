//! Refresh a changed provider and its transitive callers from declarations.
//! Unaffected definitions are read-only inputs to the shared solver.
use super::*;
use std::collections::BTreeSet;

#[derive(Clone)]
struct Candidate<'a> {
    path: &'a str,
    scope: index::Scope<'a>,
    report: crate::Report,
    functions: Index,
}
impl Snapshot {
    pub fn update(&mut self, ws: &Workspace, changed: &str) -> bool {
        if self.global_change(ws, changed) {
            *self = ws.snapshot();
            return false;
        }
        if self.package_identities_changed(ws, changed)
            || self.global_files.contains(changed)
            || ws.docs.get(changed).is_some_and(global_declarations)
            || is_interface(changed)
        {
            let mut state = Snapshot::default();
            state.reports = ws
                .solve(None, Some(&mut state), Some((self, changed)), |_| ())
                .0;
            *self = state;
            return false;
        }
        if let Some(doc) = ws.docs.get(changed) {
            self.inputs.docs.insert(changed.into(), doc.clone());
        } else {
            self.inputs.docs.remove(changed);
        }
        let mut next = Index::new();
        let candidate = ws.docs.get(changed).map(|doc| {
            let mut report = crate::Report::default();
            let bound = index::bind(changed, doc.root(), &mut report, &self.libraries, &ws.rules);
            let scope = index::link(
                changed,
                doc.root(),
                &mut next,
                &mut report,
                bound,
                &self.libraries.layouts,
                &ws.rules,
            );
            (scope, report)
        });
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
                .affected([changed], &self.declared, &next, &self.library_files);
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
        // Provider cycles can change the imported bindings of the edit itself.
        // In that case use the topological pass, not the provisional scope.
        let reusable = !provider
            || !ws.docs[changed].root().children().iter().any(|n| {
                n.kind() == "use_statement"
                    && affected.iter().any(|p| {
                        self.library_files
                            .get(p)
                            .is_some_and(|m| m == n.get("module"))
                    })
            });
        let prepared = candidate
            .filter(|_| reusable)
            .map(|(scope, report)| Candidate {
                path: changed,
                scope,
                report,
                functions: next,
            });
        if !provider
            && prepared.as_ref().is_some_and(|p| old == p.functions)
            && ws.docs.contains_key(changed)
        {
            let before: Index = old
                .keys()
                .map(|k| (k.clone(), self.resolved[k].clone()))
                .collect();
            if affected.len() == 1 {
                self.recheck(ws, affected, prepared);
                return true;
            }
            self.recheck(ws, BTreeSet::from([changed.to_owned()]), prepared.clone());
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
        self.recheck(ws, affected, prepared);
        false
    }
    fn global_change(&self, ws: &Workspace, changed: &str) -> bool {
        self.source_rules
            || !Arc::ptr_eq(&self.inputs.rules, &ws.rules)
            || !Arc::ptr_eq(&self.inputs.compiled, &ws.compiled)
            || !self.matches_other_files(ws, changed)
            || !ws.compiled.is_empty()
            || [self.inputs.docs.get(changed), ws.docs.get(changed)]
                .into_iter()
                .flatten()
                .any(|doc| {
                    doc.root().contracts().is_some_and(|c| {
                        c.terms
                            .values()
                            .any(|(_, text, _)| text.starts_with("impl"))
                    })
                })
            || self.hierarchy.composition_source(changed)
            || self.hierarchy.changed(changed, ws.docs.get(changed))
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
                !r.inference_complete()
                    || r.conflicts.is_empty()
                        && r.issues.iter().any(|d| d.code == "DuplicateDefinition")
            })
    }
    // A newly declared class can resolve an annotation in a file that
    // has no import or call edge yet. Ordinary body edits stay incremental.
    fn package_identities_changed(&self, ws: &Workspace, path: &str) -> bool {
        let identities = |doc: Option<&Document>| {
            let mut classes = crate::types::Names::new();
            if let Some(doc) = doc {
                index::classes::declare(path, doc.root(), &mut classes);
            }
            classes
        };
        identities(self.inputs.docs.get(path)) != identities(ws.docs.get(path))
    }
    // An edit hint is insufficient if the caller staged several changes.
    fn matches_other_files(&self, ws: &Workspace, changed: &str) -> bool {
        let others = |p: &(&String, &Document)| p.0 != changed;
        let mut previous = self.inputs.docs.iter().filter(others);
        for (path, doc) in ws.docs.iter().filter(others) {
            if !previous
                .next()
                .is_some_and(|(p, d)| p == path && d.same_revision(doc))
            {
                return false;
            }
        }
        previous.next().is_none()
    }
    fn recheck<'a>(
        &mut self,
        ws: &'a Workspace,
        files: BTreeSet<String>,
        mut candidate: Option<Candidate<'a>>,
    ) {
        self.declared.retain(|_, f| !files.contains(&f.def.file));
        self.resolved.retain(|_, f| !files.contains(&f.def.file));
        let mut reports = Reports::new();
        let mut scopes = BTreeMap::new();
        let mut programs = BTreeMap::new();
        let mut declarations = Index::new();
        for module in files.iter().filter_map(|p| self.library_files.get(p)) {
            self.libraries.modules.remove(module);
        }
        if let Some(c) = &candidate
            && let Some(pkg) = self.library_files.get(c.path)
        {
            let names = c.scope.packages.get(pkg).cloned().unwrap_or_default();
            extension::publish(
                &mut self.libraries,
                c.path,
                ws.docs[c.path].root(),
                pkg,
                names,
                &c.report,
            );
        }
        let mut bindings = BTreeMap::new();
        extension::populate(
            &mut self.libraries,
            files
                .iter()
                .filter(|p| candidate.as_ref().is_none_or(|c| p.as_str() != c.path))
                .filter_map(|p| ws.docs.get_key_value(p)),
            &ws.rules,
            &mut reports,
            &mut bindings,
        );
        for path in &files {
            self.dependencies.remove(path);
            self.reports.remove(path);
            let Some(doc) = ws.docs.get(path) else {
                continue;
            };
            let mut scope = if candidate.as_ref().is_some_and(|c| c.path == path) {
                let c = candidate.take().unwrap();
                reports.insert(path.clone(), c.report);
                declarations.extend(c.functions);
                c.scope
            } else {
                let out = reports.entry(path.clone()).or_default();
                let bound = bindings.remove(path).unwrap_or_else(|| {
                    index::bind(path, doc.root(), out, &self.libraries, &ws.rules)
                });
                index::link(
                    path,
                    doc.root(),
                    &mut declarations,
                    out,
                    bound,
                    &self.libraries.layouts,
                    &ws.rules,
                )
            };
            scope.hierarchy = self.hierarchy.clone();
            scope.defaults = self.defaults.clone();
            programs.insert(
                path.as_str(),
                crate::ir::Program::lower(&scope.sites, path, &ws.compiled),
            );
            scopes.insert(path.as_str(), scope);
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

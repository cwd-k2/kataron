//! A package change may alter resolution before a call edge exists. Relink
//! declarations in workspace order, then lower and infer only affected bodies.
use super::*;
use std::collections::BTreeSet;

impl Snapshot {
    pub(super) fn changed_keys(
        &self,
        rules: &crate::rules::Rules,
        defaults: &BTreeMap<String, Vec<String>>,
        hierarchy: &index::hierarchy::Hierarchy,
        libraries: &extension::Libraries,
    ) -> Option<BTreeSet<String>> {
        let prior = self.source_rules.as_deref().unwrap_or(&self.inputs.rules);
        let mut keys = prior.changed_predicates(rules)?;
        for name in self
            .defaults
            .keys()
            .chain(defaults.keys().filter(|n| !self.defaults.contains_key(*n)))
        {
            if self.defaults.get(name) != defaults.get(name) {
                keys.insert(index::imports::default_dependency(name));
            }
        }
        self.hierarchy.changed_keys(hierarchy, &mut keys);
        let prior = &self.libraries;
        for name in prior.classes.keys().chain(
            libraries
                .classes
                .keys()
                .filter(|k| !prior.classes.contains_key(*k)),
        ) {
            if prior.classes.get(name) != libraries.classes.get(name)
                || prior.layouts.changed(&libraries.layouts, name)
            {
                keys.insert(index::classes::dependency(name));
            }
        }
        Some(keys)
    }

    // Keep the linked declarations intact for the next comparison. Only
    // affected routines need a fresh copy of their unsolved input. This
    // also drops removed names before the first inference pass.
    pub(super) fn solver_inputs(
        &mut self,
        declarations: &Index,
        dirty: &BTreeSet<String>,
    ) -> Index {
        let mut inputs = std::mem::take(&mut self.resolved);
        inputs.retain(|key, _| declarations.contains_key(key));
        for (key, f) in declarations {
            if dirty.contains(&f.def.file) {
                inputs.insert(key.clone(), f.clone());
            }
        }
        debug_assert!(inputs.keys().eq(declarations.keys()));
        inputs
    }

    pub(super) fn shared_changes(
        &self,
        docs: &BTreeMap<String, Document>,
        next: &Index,
        preliminary: &Reports,
        keys: &BTreeSet<String>,
    ) -> BTreeSet<String> {
        // Providers may be removed in the same edit that adds a replacement.
        // Fresh filesystem reads can also produce new trees for unchanged text.
        let previous = &self.inputs.docs;
        let mut roots = BTreeSet::new();
        for path in previous
            .keys()
            .chain(docs.keys().filter(|p| !previous.contains_key(*p)))
        {
            let old = previous.get(path);
            let new = docs.get(path);
            if let (Some(a), Some(b)) = (old, new)
                && same_source(a, b)
            {
                continue;
            }
            roots.insert(path.clone());
            for doc in [old, new].into_iter().flatten() {
                if let Some(module) = extension::library(doc.root()) {
                    roots.extend(
                        self.dependencies
                            .readers(&index::imports::module_dependency(module))
                            .cloned(),
                    );
                }
            }
        }
        // Attaching an interface can change a declaration owned by another
        // file. Include both owners of a replaced or removed definition.
        // Compare potentially large signatures once. Old provider edges
        // already cover moved names. Seed missing-name readers explicitly
        // for additions instead of indexing both generations of the graph.
        for (key, old) in &self.declared {
            let new = next.get(key);
            if Some(old) != new {
                roots.insert(old.def.file.clone());
                if let Some(new) = new {
                    roots.insert(new.def.file.clone());
                }
            }
        }
        let mut added = Vec::new();
        for (name, f) in next {
            if !self.declared.contains_key(name) {
                roots.insert(f.def.file.clone());
                added.push(name.as_str());
            }
        }
        for (path, r) in self.reports.iter().chain(preliminary) {
            if !r.conflicts.is_empty()
                || r.issues.iter().any(|d| {
                    matches!(
                        d.code,
                        "InterfaceConflict" | "DuplicateDefinition" | "InvalidType" | "InvalidRule"
                    )
                })
            {
                roots.insert(path.clone());
            }
        }
        self.dependencies.affected(
            roots.iter().map(String::as_str),
            keys.iter().map(String::as_str).chain(added),
            &self.declared,
            &self.library_files,
        )
    }
}

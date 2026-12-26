//! A package change may alter resolution before a call edge exists. Relink
//! declarations in workspace order, then lower and infer only affected bodies.
use super::*;
use std::collections::BTreeSet;

impl Snapshot {
    pub(super) fn shared_changes(
        &self,
        changed: &str,
        docs: &BTreeMap<String, Document>,
        next: &Index,
        preliminary: &Reports,
        keys: &BTreeSet<String>,
    ) -> BTreeSet<String> {
        let mut roots = BTreeSet::from([changed.to_owned()]);
        for key in keys {
            roots.extend(self.dependencies.readers(key).cloned());
        }
        let mut identities = crate::types::Names::new();
        for doc in [self.inputs.docs.get(changed), docs.get(changed)]
            .into_iter()
            .flatten()
        {
            index::classes::declare(changed, doc.root(), &mut identities);
            if let Some(module) = extension::library(doc.root()) {
                roots.extend(
                    self.dependencies
                        .readers(&dependencies::module_key(module))
                        .cloned(),
                );
            }
        }
        for name in identities.keys() {
            roots.extend(
                self.dependencies
                    .readers(&index::classes::dependency(name))
                    .cloned(),
            );
        }
        // Attaching an interface can change a declaration owned by another
        // file. Include both owners of a replaced or removed definition.
        for (key, f) in self.declared.iter().chain(next) {
            if self.declared.get(key) != next.get(key) {
                roots.insert(f.def.file.clone());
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
            &self.declared,
            next,
            &self.library_files,
        )
    }
}

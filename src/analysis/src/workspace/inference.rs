//! Identical fixed point and final reporting for the CLI, proof replay and edits.
use super::*;
use crate::ir::Program;
use std::collections::BTreeSet;

pub(super) struct Batch<'a> {
    pub docs: &'a BTreeMap<String, Document>,
    pub scopes: BTreeMap<&'a str, index::Scope<'a>>,
    pub programs: BTreeMap<&'a str, Program<'a>>,
}
impl Batch<'_> {
    pub fn solve(
        &self,
        idx: &mut Index,
        graph: &mut dependencies::Graph,
        reports: &mut Reports,
        supplied: Option<&crate::Certificates>,
    ) {
        // Small workspaces also need enough passes for growing recursive lists
        // to reach their element bound and for callers to consume it.
        let limit = idx.len().clamp(index::infer::LIST_PREFIX + 4, 256);
        let mut dirty: BTreeSet<_> = self.programs.keys().map(|s| (*s).to_owned()).collect();
        // A body pass already builds the report. Keep the last pass that
        // saw stable inputs. A later change to any read queues it again.
        let mut stable = Reports::new();
        // Never drop a read made during an earlier inference round. Even
        // provisional types can affect which call targets a body consults.
        for pass in 0..=2 * limit {
            let mut next = BTreeSet::new();
            for path in &dirty {
                stable.remove(path);
                let mut out = reports[path].clone();
                let (updates, reads) = check::file(
                    path,
                    self.docs[path].root(),
                    &self.scopes[path.as_str()],
                    &self.programs[path.as_str()],
                    idx,
                    &mut out,
                );
                graph.extend(path, reads);
                for (name, mut value) in updates {
                    let prev = idx.get(&name);
                    if pass == limit && prev.is_some_and(|f| f.sig.ret != value.sig.ret) {
                        value.widened = true;
                        value.sig.ret = crate::types::Ty::Unknown;
                    }
                    if prev != Some(&value) {
                        // The report already describes the published result.
                        // Only changed binding inputs need another producer
                        // pass. Self calls are ordinary tracked reads.
                        if prev.is_none_or(|old| value.changes_body_input(old)) {
                            next.insert(path.clone());
                        }
                        next.extend(
                            graph
                                .readers(&name)
                                // A later reader still pending in this pass will
                                // observe the new value on its first visit.
                                .filter(|p| {
                                    self.programs.contains_key(p.as_str())
                                        && (*p <= path || !dirty.contains(*p))
                                })
                                .cloned(),
                        );
                        idx.insert(name, value);
                    }
                }
                if !next.contains(path) {
                    stable.insert(path.clone(), out);
                }
            }
            if next.is_empty() {
                break;
            }
            if pass == 2 * limit {
                // Widening changes the input index outside the worklist.
                stable.clear();
                for f in idx.values_mut().filter(|f| {
                    !f.explicit_effects && self.programs.contains_key(f.def.file.as_str())
                }) {
                    f.sig.effects = None;
                }
                for r in reports.values_mut() {
                    r.incomplete = true;
                    r.emit(0..0, "Unchecked", "inference did not converge");
                }
            }
            dirty = next;
        }
        for (&path, program) in &self.programs {
            let doc = &self.docs[path];
            let out = reports.get_mut(path).unwrap();
            let scope = &self.scopes[path];
            if let Some(checked) = stable.remove(path) {
                *out = checked;
            } else {
                debug_assert!(out.incomplete);
                let (_, reads) = check::file(path, doc.root(), scope, program, idx, out);
                graph.extend(path, reads);
            }
            let links = index::lookup::Lookup::new(idx);
            index::imports::links(path, doc, &links, out);
            let mut names = links.finish();
            names.extend(index::classes::references(doc.root()).map(index::classes::dependency));
            names.extend(
                scope
                    .explicit
                    .packages
                    .keys()
                    .map(|name| index::classes::dependency(name)),
            );
            for request in &out.pending {
                request.dependencies(&mut names);
            }
            let proofs = scope
                .rules
                .proof_environments(&scope.explicit.packages, &mut names)
                .unwrap_or_else(|err| {
                    out.emit(0..0, "InvalidRule", err);
                    BTreeMap::new()
                });
            graph.shared(path, names);
            out.compiled = program.compiled.clone();
            out.finish(
                |at| proofs.get(doc.package_at(at)).unwrap_or(scope.rules),
                supplied.map(|files| files[path].as_slice()),
            );
            out.issues.sort_by_key(|d| d.span.start);
            out.issues.dedup();
        }
        index::infer::check_cycles(&self.scopes, idx, reports, |path| graph.cyclic(path));
    }
}

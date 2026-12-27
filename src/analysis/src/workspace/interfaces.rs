//! Suppress malformed interfaces before rule collection, imports and inference.
use super::{Document, Reports, Snapshot, is_interface, same_source};
use std::{borrow::Cow, collections::BTreeMap};

mod validate;

/// Syntax and declaration surface only. Imports are linked by the workspace.
pub fn validate_interface(doc: &Document) -> crate::Report {
    let mut report = crate::Report::default();
    validate::validate(doc, &mut report);
    report
}

type Documents = BTreeMap<String, Document>;

// Preserve the original buffer and offsets for the editor. Only an invalid
// interface requires a filtered view. No partial exports or rules may leak.
pub(super) fn validated<'a>(
    docs: &'a Documents,
    reports: &mut Reports,
    previous: Option<&mut Snapshot>,
) -> Cow<'a, Documents> {
    // Only successfully validated interfaces enter this cache. Removed or
    // replaced sources lose both syntax and annotation reuse together.
    let retained = previous.map(|prior| {
        prior.interfaces.retain(|path, _| {
            prior
                .inputs
                .docs
                .get(path)
                .zip(docs.get(path))
                .is_some_and(|(a, b)| same_source(a, b))
        });
        &prior.interfaces
    });
    let mut view = Cow::Borrowed(docs);
    for (path, doc) in docs.iter().filter(|(p, _)| is_interface(p)) {
        if retained.is_some_and(|valid| valid.contains_key(path)) {
            continue;
        }
        let out = reports.entry(path.clone()).or_default();
        validate::validate(doc, out);
        if !out.issues.is_empty() {
            view.to_mut()
                .insert(path.clone(), Document::new(String::new()));
        }
    }
    view
}

//! Suppress malformed interfaces before rule collection, imports and inference.
use super::{Document, Reports, Snapshot, is_interface, same_source};
use std::{borrow::Cow, collections::BTreeMap};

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
    if let Some(message) = crate::stdlib::bundled_error()
        && let Some(path) = docs.keys().next()
    {
        reports.entry(path.clone()).or_default().emit(
            0..0,
            "InvalidRule",
            format!("invalid bundled rules: {message}"),
        );
    }
    for (path, doc) in docs.iter().filter(|(p, _)| is_interface(p)) {
        if retained.is_some_and(|valid| valid.contains_key(path)) {
            continue;
        }
        let out = reports.entry(path.clone()).or_default();
        crate::extension::validate(doc, out);
        if out.issues.is_empty()
            && crate::extension::library(doc.root()) == Some("Kataron::Perl::Rules")
            && let Err((span, message)) = crate::stdlib::validate_source(&doc.text)
        {
            out.emit(span, "InvalidRule", message);
        }
        if !out.issues.is_empty() {
            view.to_mut()
                .insert(path.clone(), Document::new(String::new()));
        }
    }
    view
}

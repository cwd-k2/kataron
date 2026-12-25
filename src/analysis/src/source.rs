//! Source discovery is shared by directory scans and editor notifications.
use crate::Document;
use std::path::Path;

pub(crate) fn module_name(name: &str) -> bool {
    name.split("::").all(crate::rules::identifier)
}

pub fn is_interface(path: impl AsRef<Path>) -> bool {
    path.as_ref().extension().is_some_and(|x| x == "pt")
}
pub fn is_source(path: &Path) -> bool {
    is_interface(path)
        || matches!(
            path.extension().and_then(|s| s.to_str()),
            Some("pl" | "pm" | "t")
        )
}
// A .pt export list is authoritative even when its .pm sorts later.
pub(crate) fn providers(
    docs: &std::collections::BTreeMap<String, Document>,
) -> impl Iterator<Item = (&String, &Document)> {
    docs.iter()
        .filter(|(p, _)| !is_interface(p))
        .chain(docs.iter().filter(|(p, _)| is_interface(p)))
}

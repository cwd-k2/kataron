//! Source discovery is shared by directory scans and editor notifications.
use crate::Document;
pub use crate::extension::{ImportArguments, import_arguments, literal};
use crate::syntax::Expr;
use std::path::Path;

pub fn qualify(pkg: &str, name: &str) -> String {
    if name.contains("::") {
        name.into()
    } else {
        format!("{pkg}::{name}")
    }
}
pub fn params(node: Expr<'_>) -> Vec<Expr<'_>> {
    node.child("signature")
        .map(|n| n.children())
        .unwrap_or_default()
}
pub fn identifier(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub fn module_name(name: &str) -> bool {
    name.split("::").all(crate::source::identifier)
}

pub(crate) fn numeric_literal(text: &str) -> bool {
    text.trim().parse::<f64>().is_ok()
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

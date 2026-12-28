//! Source discovery is shared by directory scans and editor notifications.
use crate::Document;
pub use crate::extension::{ImportArguments, import_arguments, literal};
pub use crate::stdlib::dispatch::{Versions, versions};
use crate::syntax::Expr;
use std::path::Path;

/// Embedded static imports have no runtime initialization. Ordinary Perl
/// packages retain their load order even when all requested names are types.
pub fn static_import(node: Expr<'_>) -> bool {
    if node.kind() != "use_statement" {
        return false;
    }
    let module = node.get("module");
    module == "Kataron"
        || crate::extension::STANDARD.modules.contains_key(module)
        || kataron_models::RULE_PROVIDERS
            .iter()
            .any(|(pkg, _)| *pkg == module)
}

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
            Some("pl" | "pm" | "t" | "psgi")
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

/// Literal text for static declarations. Import rewrite spans still use literal.
pub fn quoted_literal(n: Expr<'_>) -> Option<&str> {
    if let Some(value) = literal(n) {
        return Some(value);
    }
    let s = n.text();
    if n.kind() == "string_literal" && !s.contains('\\') {
        for (open, close) in [("q{", '}'), ("q[", ']'), ("q(", ')'), ("q<", '>')] {
            if let Some(value) = s.strip_prefix(open) {
                return value.strip_suffix(close);
            }
        }
    }
    None
}

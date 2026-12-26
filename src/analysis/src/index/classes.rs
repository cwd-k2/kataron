//! Package identities are visible before their private layouts. This lets
//! a field mention a union that in turn contains the enclosing package.
use super::*;
use crate::types::{Definition, Ty};
mod attributes;
mod initialization;
mod layouts;
mod members;
pub(crate) use attributes::{Attribute, Initializer, method_names};
pub(crate) use layouts::Layouts;
pub(super) use members::Members;

pub(super) struct Hook<'a> {
    pub receiver: Option<Expr<'a>>,
    pub role: bool,
}

pub(crate) fn is_contract(text: &str) -> bool {
    text.strip_prefix("def")
        .and_then(|tail| tail.trim_start().strip_prefix("__PACKAGE__"))
        .is_some_and(|tail| tail.trim_start().starts_with(['<', ':']))
}
fn identity(pkg: &str, params: Vec<String>) -> Definition {
    let body = if params.is_empty() {
        Object(pkg.into())
    } else {
        Generic(pkg.into(), params.iter().cloned().map(Var).collect())
    };
    Definition {
        params,
        body,
        requires: vec![],
    }
}
pub(crate) fn declare(path: &str, root: Expr<'_>, names: &mut Names) {
    for (pkg, n) in root.module_items() {
        if let Some((_, text, h)) = n.contracts().and_then(|c| c.terms.get(&n.span().start))
            && is_contract(text)
            && let Ok((_, params, _)) = contract::head(text[3..].trim(), h)
        {
            names.insert(pkg.into(), identity(pkg, params));
        } else if n.native_class()
            || (pkg != "main"
                && n.header().is_some_and(|header| {
                    matches!(header.result.as_deref(), Some("__PACKAGE__" | "__CLASS__"))
                }))
            || (n.kind() == "package_statement" && crate::source::is_interface(path))
            || (n.kind() == "use_statement" && attributes::framework(n.get("module")))
        {
            names
                .entry(pkg.into())
                .or_insert_with(|| identity(pkg, vec![]));
        }
    }
}
// A single colon separates fields or binders. Only a pair joins names.
fn type_names(mut text: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
        text = text.trim_start_matches(|c| !ident(c));
        if text.is_empty() {
            return None;
        }
        let start = text;
        loop {
            text = text.trim_start_matches(ident);
            let Some(next) = text.strip_prefix("::") else {
                break;
            };
            text = next;
        }
        Some(&start[..start.len() - text.len()])
    })
}
/// Record misses as well as hits so a newly added package can resolve
/// a previously invalid annotation without an explicit import.
pub(crate) fn references(root: Expr<'_>) -> impl Iterator<Item = &str> {
    root.contracts().into_iter().flat_map(|contracts| {
        contracts
            .terms
            .values()
            .map(|(_, text, _)| text)
            .chain(contracts.variables.values())
            .chain(
                contracts
                    .subs
                    .values()
                    .flat_map(|h| h.result.iter().chain(h.args.iter().flatten())),
            )
            .chain(contracts.validations.values())
            .flat_map(|raw| type_names(raw))
    })
}
pub(crate) fn dependency(name: &str) -> String {
    format!("#class:{name}")
}
pub(super) fn referenced(root: Expr<'_>, libs: &extension::Libraries) -> Names {
    let mut names = Names::new();
    if !libs.classes.is_empty() {
        for name in references(root) {
            if let Some(class) = libs.classes.get(name) {
                names.entry(name.into()).or_insert_with(|| class.clone());
            }
        }
    }
    names
}
pub(super) fn import(
    pkg: &str,
    libs: &extension::Libraries,
    referenced: &Names,
    names: &mut Names,
) {
    let classes = &libs.classes;
    let this = classes
        .get(pkg)
        .cloned()
        .unwrap_or_else(|| identity(pkg, vec![]));
    if pkg != "main" || classes.contains_key(pkg) {
        names.insert("__PACKAGE__".into(), this);
    }
    for (name, class) in referenced {
        names.entry(name.clone()).or_insert_with(|| class.clone());
    }
}

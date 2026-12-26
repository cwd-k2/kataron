//! Package identities are visible before their private layouts. This lets
//! a field mention a union that in turn contains the enclosing package.
use super::*;
use crate::types::{Definition, Ty};
mod attributes;
pub(super) use attributes::{framework, members};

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
pub(super) fn import(root: Expr<'_>, pkg: &str, libs: &extension::Libraries, names: &mut Names) {
    let classes = &libs.classes;
    let this = classes
        .get(pkg)
        .cloned()
        .unwrap_or_else(|| identity(pkg, vec![]));
    if pkg != "main" || classes.contains_key(pkg) {
        names.insert("__PACKAGE__".into(), this);
    }
    if !classes.is_empty()
        && let Some(contracts) = root.contracts()
    {
        for raw in contracts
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
        {
            for name in type_names(raw) {
                if let Some(class) = classes.get(name) {
                    names.entry(name.into()).or_insert_with(|| class.clone());
                }
            }
        }
    }
}
pub(super) fn layouts(
    path: &str,
    items: &[(&str, Expr<'_>)],
    packages: &mut BTreeMap<String, Names>,
    out: &mut Report,
) {
    for &(pkg, n) in items {
        let Some((site, text, h)) = n.contracts().and_then(|c| c.terms.get(&n.span().start)) else {
            continue;
        };
        if !is_contract(text) {
            continue;
        }
        let names = packages.get_mut(pkg).unwrap();
        let mut parse = || -> Result<(), String> {
            let (name, params, tail) = contract::head(text[3..].trim(), h)?;
            let tail = tail
                .strip_prefix(':')
                .and_then(|s| s.trim().strip_prefix("Type"))
                .ok_or("expected : Type")?
                .trim();
            if pkg == "main" || name != "__PACKAGE__" || names.contains_key("#layout") {
                return Err("expected a unique package contract in a named package".into());
            }
            if !tail.is_empty() {
                if !tail.starts_with('{') {
                    return Err("expected fields in braces".into());
                }
                let fields = signature::contract::value(&format!("+{tail}"), names, &params)?;
                names.insert("#fields".into(), fields.into());
            }
            let owner = names["__PACKAGE__"].clone();
            names.insert("#layout".into(), owner.clone());
            out.static_heads.insert(site.start, name.into());
            let start = site.start + text.find(name).unwrap();
            let span = start..start + name.len();
            out.symbols.push(crate::Symbol {
                name: pkg.into(),
                span: span.clone(),
                def: Location {
                    file: path.into(),
                    span,
                },
                ty: owner.body,
                declaration: true,
            });
            Ok(())
        };
        if let Err(e) = parse() {
            out.emit(site.clone(), "InvalidType", e)
        }
    }
}
pub(crate) fn fields(names: &Names) -> Option<&crate::types::Fields> {
    match &names.get("#fields")?.body {
        Ty::Record(fields) => Some(fields),
        _ => None,
    }
}

// The field and the public method have separate names. The variable is
// visible only inside class bodies, including implicit method receivers.
pub(super) fn native_fields(
    statements: &[(&str, Expr<'_>)],
    packages: &mut BTreeMap<String, Names>,
    out: &mut Report,
) {
    for &(pkg, n) in statements {
        if n.native_class() {
            packages
                .get_mut(pkg)
                .unwrap()
                .insert("#native".into(), Unknown.into());
        }
        if n.kind() != "expression_statement" {
            continue;
        }
        let ns = packages.get_mut(pkg).unwrap();
        if !ns.contains_key("#native") {
            continue;
        }
        let Some(field) = n.first().and_then(|node| {
            let var = node.field("left").unwrap_or(node);
            var.text()
                .starts_with("field ")
                .then(|| var.child("scalar"))
                .flatten()
        }) else {
            continue;
        };
        let declared = fields(ns)
            .and_then(|fs| fs.get(&field.text()[1..]))
            .map(|p| p.0.clone());
        let ty = if let Some(raw) = field.contract() {
            match signature::contract::value(raw, ns, &ns["__PACKAGE__"].params) {
                Ok(t) => {
                    if declared.as_ref().is_some_and(|d| d != &t) {
                        out.emit(field.span(), "TypeMismatch", "conflicting field types")
                    }
                    t
                }
                Err(e) => {
                    out.emit(field.span(), "InvalidType", e);
                    Unknown
                }
            }
        } else {
            declared.unwrap_or(Unknown)
        };
        ns.insert(format!("#field:{}", field.text()), ty.into());
    }
}

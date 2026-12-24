pub(crate) mod contract;
mod data;
mod declarations;
pub(crate) mod dictionary;
pub(crate) mod imports;
use crate::{
    Location, Report, extension, signature,
    syntax::Expr,
    types::{Definition, Names, Sig, Ty::*},
};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Function {
    pub mutates: std::collections::BTreeSet<usize>,
    pub def: Location,
    pub parameters: Vec<String>,
    pub sig: Sig,
    pub minimum: usize,
    pub variadic: bool,
    pub annotated: bool,
    pub explicit_effects: bool,
}
pub(crate) fn dictionary_key(ty: &crate::types::Ty) -> String {
    format!("#impl:{ty:?}")
}
pub(crate) type Index = BTreeMap<String, Function>;
pub(crate) fn qualify(pkg: &str, name: &str) -> String {
    if name.contains("::") {
        name.into()
    } else {
        format!("{pkg}::{name}")
    }
}
pub(crate) fn params(node: Expr<'_>) -> Vec<Expr<'_>> {
    node.child("signature")
        .map(|n| n.children())
        .unwrap_or_default()
}
pub(crate) mod infer;
pub(crate) use infer::implicit_parameters;
fn header(key: Expr<'_>, names: &Names) -> Result<(String, Vec<String>), String> {
    signature::header(
        extension::literal(key).ok_or("expected a literal type head")?,
        names,
    )
}

pub(crate) fn is_definition(n: Expr<'_>) -> bool {
    matches!(
        n.get("function"),
        "data" | "newtype" | "type" | "refine" | "prove"
    )
}
pub(crate) fn declarations(root: Expr<'_>) -> Vec<(&str, Expr<'_>)> {
    let mut pkg = "main";
    let mut out = vec![];
    for n in root.declaration_candidates() {
        match n.kind() {
            "package_statement" => pkg = n.get("name"),
            "subroutine_declaration_statement" if n.top_level() => out.push((pkg, n)),
            "expression_statement" if n.declaration() => {
                if let Some(call) = n.first() {
                    out.push((pkg, call));
                }
            }
            _ => {}
        }
    }
    out
}
pub(crate) struct Scope<'a> {
    pub packages: BTreeMap<String, Names>,
    pub blocked: std::collections::BTreeSet<(usize, String)>,
    pub defaults: std::sync::Arc<BTreeMap<String, Vec<String>>>,
    pub projected: std::collections::BTreeSet<usize>,
    pub rules: &'a crate::rules::Rules,
}
pub(crate) fn collect<'a>(
    path: &str,
    root: Expr<'_>,
    idx: &mut Index,
    out: &mut Report,
    libs: &extension::Libraries,
    rules: &'a crate::rules::Rules,
) -> Scope<'a> {
    root.report_errors(out);
    let items = declarations(root);
    let mut packages = BTreeMap::new();
    let statements = root.children();
    let mut primary = "main";
    for pkg in std::iter::once("main").chain(
        statements
            .iter()
            .filter(|n| n.kind() == "package_statement")
            .map(|n| n.get("name")),
    ) {
        if packages.contains_key(pkg) {
            continue;
        }
        if primary == "main" {
            primary = pkg
        }
        let mut names = extension::imports(root, pkg, libs, out);
        rules.imports(root, pkg, &mut names, out);
        packages.insert(pkg.to_owned(), names);
    }
    for &(pkg, n) in &items {
        let names = packages.entry(pkg.into()).or_default();
        if let Some((span, text, h)) = n.contracts().and_then(|t| t.terms.get(&n.span().start)) {
            if text.starts_with("def $")
                || text.starts_with("impl") && text.contains('$') && text.contains("axiom()")
            {
                out.emit(
                    span.clone(),
                    "Unchecked",
                    "computed declaration requires a generated definition",
                );
                continue;
            }
            if let Err(e) = contract::collect((path, pkg), span, text, h, names, idx, out) {
                out.emit(span.clone(), "InvalidType", e)
            }
            continue;
        }
        if n.computed() {
            match n.get("function") {
                "prove" => out.emit(
                    n.span(),
                    "InvalidClaim",
                    "prove requires a static proposition",
                ),
                "type" => rules.generated(pkg, names),
                _ => {}
            }
            continue;
        }
        if !is_definition(n) {
            continue;
        }
        if n.get("function") == "prove" {
            crate::obligation::claim(n, names, out);
            continue;
        }
        if n.get("function") == "data" {
            data::collect(path, pkg, n, names, idx, out);
            continue;
        }
        declarations::collect(path, pkg, n, names, idx, out);
    }
    let projected = crate::rules::project(rules, path, root, &packages[primary], idx, out);
    for (pkg, n) in items {
        let names = &packages[pkg];
        let Some(name) = n.field("name") else {
            continue;
        };
        let ps = params(n);
        let mut minimum = ps
            .iter()
            .filter(|p| p.kind() == "mandatory_parameter")
            .count();
        let ann = n.annotation(out);
        let typed = n.header().is_some() || ann.is_some();
        let parsed = n
            .header()
            .map(|h| signature::contract::signature(h, names, &[]))
            .or_else(|| ann.map(|a| signature::signature(a.get("value"), names)));
        let sig = match parsed {
            Some(Ok(mut sig)) => {
                // A partial contract leaves the other slots open to inference.
                // Only generalize projections when the result is also implicit.
                if sig.ret == Unknown && sig.args.contains(&Unknown) {
                    for (slot, inferred) in sig.args.iter_mut().zip(infer::signature(n, &ps).args) {
                        if *slot == Unknown {
                            if let Var(var) = inferred {
                                let mut fresh = var;
                                while sig.vars.contains(&fresh) {
                                    fresh.push('_');
                                }
                                sig.vars.push(fresh.clone());
                                *slot = Var(fresh)
                            }
                        }
                    }
                }
                if n.field("body").is_none() && n.child("signature").is_none() {
                    minimum = sig.args.len();
                } else if ps.len() != sig.args.len() {
                    out.emit(
                        name.span(),
                        "SignatureArity",
                        format!("{} parameter(s), {} annotated", ps.len(), sig.args.len()),
                    )
                }
                sig
            }
            Some(Err(e)) => {
                out.emit(ann.unwrap_or(name).span(), "InvalidSignature", e);
                continue;
            }
            None => infer::signature(n, &ps),
        };
        let id = qualify(pkg, name.text());
        let def = Location {
            file: path.into(),
            span: name.span(),
        };
        let implicit = n.child("signature").is_none() && !typed;
        if idx
            .insert(
                id.clone(),
                Function {
                    mutates: Default::default(),
                    def,
                    parameters: ps
                        .iter()
                        .map(|p| p.first().map_or(String::new(), |v| v.text().into()))
                        .collect(),
                    explicit_effects: sig.effects.is_some(),
                    sig,
                    minimum,
                    variadic: implicit
                        || ps.last().is_some_and(|p| p.kind() == "slurpy_parameter")
                            && ann.is_none(),
                    annotated: typed,
                },
            )
            .is_some()
        {
            out.emit(
                name.span(),
                "DuplicateDefinition",
                format!("duplicate definition of {id}"),
            )
        }
    }
    Scope {
        defaults: Default::default(),
        packages,
        blocked: out.blocked_imports.clone(),
        projected,
        rules,
    }
}

pub(crate) mod contract;
mod data;
mod generated;
pub(crate) mod hierarchy;
pub(crate) mod interfaces;
pub(crate) mod lookup;
pub(crate) mod objects;

pub(crate) mod dictionary;
pub(crate) mod imports;
use crate::{
    Location, Report, extension, signature,
    syntax::Expr,
    types::{Definition, Names, Sig, Ty::*},
};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Instance {
    Fixed(String),
    Invocant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Accessor {
    FieldKey(String),
    ClassConstant(String),
    Fluent,
    Property,
    Read,
    Write,
    ReadOnlySetter,
    Constructor,
    Group(String),
}
pub(crate) mod results;
pub(crate) use results::{ArgumentKind, Demand, Operation, Projection, ResultSource, Step};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Tag {
    pub input: usize,
    pub values: Vec<String>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Demands {
    pub calls: std::collections::BTreeSet<Demand>,
    pub numeric: std::collections::BTreeSet<(Tag, usize)>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Function {
    pub demands: Demands,
    pub result_source: Option<ResultSource>,
    pub returns_digits: bool,
    pub generated: Option<Accessor>,
    pub instance: Option<Instance>,
    pub widened: bool,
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
pub(crate) fn declarations(root: Expr<'_>) -> Vec<(&str, Expr<'_>)> {
    let mut pkg = "main";
    let mut out = root
        .module_items()
        .into_iter()
        .filter(|(_, n)| !n.top_level() && n.kind() == "subroutine_declaration_statement")
        .collect::<Vec<_>>();
    for n in root.declaration_candidates() {
        match n.kind() {
            "package_statement" if n.top_level() && n.child("block").is_none() => {
                pkg = n.get("name")
            }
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
    pub hierarchy: std::sync::Arc<hierarchy::Hierarchy>,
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
    let statements = root
        .module_items()
        .into_iter()
        .map(|(_, s)| s)
        .collect::<Vec<_>>();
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
        // Interface methods can name their own dispatch class without
        // inventing a storage layout or a runtime constructor.
        if crate::source::is_interface(path) {
            names.insert("Self".into(), Object(pkg.into()).into());
        }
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
        }
    }
    let projected = crate::rules::project(rules, path, root, &packages[primary], idx, out);
    let bodies: std::collections::BTreeSet<_> = items
        .iter()
        .filter(|(_, n)| n.field("body").is_some())
        .map(|(pkg, n)| qualify(pkg, n.get("name")))
        .collect();
    let mut replacements = std::collections::BTreeSet::new();
    let mut package = "main";
    for stmt in &statements {
        if stmt.kind() == "package_statement" {
            package = stmt.get("name");
        }
        if stmt.kind() == "phaser_statement" && stmt.text().starts_with("BEGIN") {
            if let Some(block) = stmt.child("block") {
                for line in block.children() {
                    if let Some(call) = line.first().filter(|v| v.kind() == "undef_expression") {
                        let arg = call.first().and_then(|v| v.list().first().copied());
                        if let Some(name) =
                            arg.and_then(|a| a.text().strip_prefix('&')).filter(|s| {
                                s.chars()
                                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | ':'))
                            })
                        {
                            replacements.insert((qualify(package, name), stmt.span().end));
                        }
                    }
                }
            }
        }
    }
    for (pkg, n) in items {
        let names = &packages[pkg];
        let Some(name) = n.field("name") else {
            continue;
        };
        // Bare forward declarations reserve a name, not a second body.
        if n.field("body").is_none()
            && n.header().is_none()
            && n.child("signature").is_none()
            && bodies.contains(&qualify(pkg, name.text()))
        {
            continue;
        }
        let ps = params(n);
        let mut minimum = ps
            .iter()
            .filter(|p| p.kind() == "mandatory_parameter")
            .count();
        let typed = n.header().is_some();
        let parsed = n
            .header()
            .map(|h| signature::contract::signature(h, names, &[]));
        let mut sig = match parsed {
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
                out.emit(name.span(), "InvalidSignature", e);
                continue;
            }
            None => infer::signature(n, &ps),
        };
        // Only an implementation has an inferable effect row. Start at
        // the empty set so recursive calls add effects to a least fixed point.
        let explicit_effects = n.header().is_some_and(|h| h.effects.is_some());
        if !explicit_effects && n.field("body").is_some() {
            sig.effects = Some(Default::default());
        }
        let id = qualify(pkg, name.text());
        let def = Location {
            file: path.into(),
            span: name.span(),
        };
        let implicit = n.child("signature").is_none() && !typed;
        let replace = replacements
            .iter()
            .find(|(key, at)| key == &id && *at < n.span().start)
            .cloned();
        if let Some(key) = &replace {
            replacements.remove(key);
        }
        if let Some(previous) = idx
            .insert(
                id.clone(),
                Function {
                    demands: Default::default(),
                    result_source: None,
                    returns_digits: false,
                    generated: None,
                    instance: None,
                    widened: false,
                    mutates: Default::default(),
                    def,
                    parameters: ps
                        .iter()
                        .map(|p| p.first().map_or(String::new(), |v| v.text().into()))
                        .collect(),
                    explicit_effects,
                    sig,
                    minimum,
                    variadic: implicit || ps.last().is_some_and(|p| p.kind() == "slurpy_parameter"),
                    annotated: typed,
                },
            )
            .filter(|_| replace.is_none())
        {
            out.conflicts.insert(previous.def.file);
            out.conflicts.insert(path.into());
            out.emit(
                name.span(),
                "DuplicateDefinition",
                format!("duplicate definition of {id}"),
            )
        }
    }
    objects::collect(path, root, idx);
    generated::collect(path, root, idx);
    Scope {
        hierarchy: Default::default(),
        defaults: Default::default(),
        packages,
        blocked: out.blocked_imports.clone(),
        projected,
        rules,
    }
}

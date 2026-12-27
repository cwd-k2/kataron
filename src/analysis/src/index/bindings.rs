//! Bind package imports and static declarations before projecting functions.
use super::*;
pub(crate) fn declarations<'a>(
    root: Expr<'a>,
    statements: &[(&'a str, Expr<'a>)],
) -> Vec<(&'a str, Expr<'a>)> {
    let mut pkg = "main";
    let owners: BTreeMap<_, _> = statements.iter().map(|(pkg, n)| (n.id(), *pkg)).collect();
    let mut out = statements
        .iter()
        .copied()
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
                    let owner = owners.get(&n.id()).copied().unwrap_or(pkg);
                    out.push((owner, call));
                }
            }
            _ => {}
        }
    }
    out
}
/// Resolve type names before linking executable declarations. The same
/// bindings serve exports, local axioms, and the routine index.
pub(crate) struct Bindings<'a> {
    pub packages: BTreeMap<String, Names>,
    pub(super) items: Vec<(&'a str, Expr<'a>)>,
    pub(super) statements: Vec<(&'a str, Expr<'a>)>,
}
pub(crate) fn bind<'a>(
    path: &str,
    root: Expr<'a>,
    out: &mut Report,
    libs: &extension::Libraries,
    rules: &crate::rules::Rules,
) -> Bindings<'a> {
    root.report_errors(|span, message| out.emit(span, "Syntax", message));
    let statements = root.module_items();
    let items = declarations(root, &statements);
    let mut packages = BTreeMap::new();
    let referenced = classes::referenced(root, libs);
    for pkg in std::iter::once("main").chain(
        statements
            .iter()
            .filter(|(_, n)| n.kind() == "package_statement")
            .map(|(_, n)| n.get("name")),
    ) {
        if packages.contains_key(pkg) {
            continue;
        }
        let mut names = extension::imports(root, pkg, libs, out);
        rules.imports(root, pkg, &mut names, out);
        classes::import(pkg, libs, &referenced, &mut names);
        packages.insert(pkg.to_owned(), names);
    }
    for &(pkg, n) in &items {
        let names = packages.entry(pkg.into()).or_default();
        if let Some((span, text, h)) = n.contracts().and_then(|t| t.terms.get(&n.span().start)) {
            if classes::is_contract(text) {
                continue;
            }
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
            // Locals are elaborated in source order alongside annotations,
            // after the enclosing signature has bound its parameters.
            if text.starts_with("def") && n.lexical_block().is_some() {
                continue;
            }
            if let Err(e) = contract::collect((path, None), span, text, h, names, out) {
                out.emit(span.clone(), "InvalidType", e)
            }
        }
    }

    Bindings {
        packages,
        items,
        statements,
    }
}

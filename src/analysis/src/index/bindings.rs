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
    // Only declarations owned by this document. Imported and lexical
    // bindings never install project-wide inference rules.
    terms: Vec<(&'a str, String, crate::Span)>,
    pub(super) items: Vec<(&'a str, Expr<'a>)>,
    pub(super) statements: Vec<(&'a str, Expr<'a>)>,
}
impl Bindings<'_> {
    pub(crate) fn libraries(&self) -> impl Iterator<Item = &str> {
        self.statements
            .iter()
            .filter_map(|(pkg, n)| extension::export_list(*n).map(|_| *pkg))
    }

    pub(crate) fn constants(
        &self,
    ) -> impl Iterator<Item = (&str, &str, &crate::Span, &crate::types::reduction::Value)> {
        self.terms.iter().filter_map(|(pkg, name, span)| {
            let value = self.packages[*pkg][name].body.as_constant()?;
            Some((*pkg, name.as_str(), span, value))
        })
    }
}

fn has_numeric_pragma(root: Expr<'_>) -> bool {
    let modes = ["integer", "bigint", "bignum", "bigrat"];
    if !modes.iter().any(|m| root.text().contains(m)) {
        return false;
    }
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        if node.kind() == "use_statement" && modes.contains(&node.get("module")) {
            return true;
        }
        pending.extend(node.children());
    }
    false
}

pub(crate) fn bind<'a>(
    path: &str,
    root: Expr<'a>,
    out: &mut Report,
    libs: &extension::Libraries,
    rules: &crate::rules::Rules,
) -> Bindings<'a> {
    root.report_errors(|span, message| out.emit(span, "Syntax", message));
    // Never assume ordinary Perl arithmetic where lexical pragmas can
    // change it. The conservative scope includes nested and imported defs.
    out.nonstandard_arithmetic = has_numeric_pragma(root);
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
    let mut pending = BTreeMap::<_, Vec<_>>::new();
    for &(pkg, n) in &items {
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
            pending
                .entry(pkg)
                .or_default()
                .push((span, text.as_str(), h));
        }
    }
    let mut owned = vec![];
    for (pkg, terms) in pending {
        let names = packages.entry(pkg.into()).or_default();
        let start = out.symbols.len();
        bind_package(path, pkg, terms, names, out);
        owned.extend(
            out.symbols[start..]
                .iter()
                .filter(|s| s.declaration && matches!(s.ty, Static(_)))
                .map(|s| (pkg, s.name.clone(), s.span.clone())),
        );
    }

    Bindings {
        terms: owned,
        packages,
        items,
        statements,
    }
}

// A type in a package can mention a later definition. Retry only failed
// declarations, and only while another declaration made progress. Never
// retry local definitions or let a declaration assume its own conclusion.
type Declaration<'a> = (&'a crate::Span, &'a str, &'a crate::syntax::Header);

fn bind_package(
    path: &str,
    pkg: &str,
    mut terms: Vec<Declaration<'_>>,
    names: &mut Names,
    out: &mut Report,
) {
    // Bound repeated work on malformed editor input. Reversing the pending
    // list resolves a chain written in reverse order in one additional pass.
    let mut budget = terms.len().saturating_mul(32);
    loop {
        let before = names.len();
        budget = budget.saturating_sub(terms.len());
        let mut deferred = Vec::new();
        for (span, text, h) in terms {
            if let Err(reason) = contract::collect(
                path,
                contract::Site::Package(pkg),
                span,
                text,
                h,
                names,
                out,
            ) {
                deferred.push(((span, text, h), reason));
            }
        }
        if deferred.is_empty() {
            return;
        }
        if names.len() == before || deferred.len() > budget {
            for ((span, _, _), reason) in deferred {
                if names.len() == before {
                    out.emit(span.clone(), "InvalidType", reason);
                } else {
                    out.emit(span.clone(), "Unchecked", "package resolution limit");
                }
            }
            return;
        }
        terms = deferred.into_iter().rev().map(|(term, _)| term).collect();
    }
}

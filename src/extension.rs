//! Read-only interfaces to local type providers. Resolve dependencies from
//! literal declarations. Loading a project never invokes Perl's import().
use crate::{
    Document, Report, Symbol,
    index::{self, Index},
    signature,
    syntax::Expr,
    types::Names,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(crate) struct Library {
    names: Names,
    symbols: BTreeMap<String, Symbol>,
    public: BTreeSet<String>,
    defaults: BTreeSet<String>,
    dedicated: bool,
    listed: bool,
    exports: BTreeSet<String>,
}
pub(crate) type Libraries = BTreeMap<String, Library>;

fn dedicated(root: Expr<'_>) -> bool {
    root.children()
        .iter()
        .any(|n| n.kind() == "use_statement" && n.get("module") == "Kataron::Library")
}
pub(crate) fn library(root: Expr<'_>) -> Option<&str> {
    if !dedicated(root)
        && !root.contracts().is_some_and(|c| !c.terms.is_empty())
        && !root
            .children()
            .into_iter()
            .any(|n| export_list(n).is_some())
    {
        return None;
    }
    root.children()
        .into_iter()
        .find(|n| n.kind() == "package_statement")
        .map(|n| n.get("name"))
        .or_else(|| dedicated(root).then_some("main"))
}

pub(crate) fn export_list(n: Expr<'_>) -> Option<(bool, Expr<'_>)> {
    if n.kind() != "expression_statement" {
        return None;
    }
    let assign = n.first()?;
    let left = assign.field("left")?;
    let key = left.field("variable").unwrap_or(left).text();
    if !matches!(key, "@EXPORT" | "@EXPORT_OK") || assign.get("operator") != "=" {
        return None;
    }
    let rhs = assign.field("right")?;
    if rhs.kind() != "quoted_word_list" {
        return None;
    }
    let words = rhs.field("content")?;
    Some((key == "@EXPORT", words))
}

pub(crate) fn exports(docs: &BTreeMap<String, Document>, rules: &crate::rules::Rules) -> Libraries {
    let mut pending = BTreeMap::new();
    let mut libs = Libraries::new();
    for (path, doc) in docs {
        if let Some(pkg) = library(doc.root()) {
            pending.insert(pkg, (path, doc.root()));
        }
    }
    // Resolve bottom up. Do not invent a declaration to break a cycle.
    while !pending.is_empty() {
        let ready = pending
            .iter()
            .filter_map(|(&pkg, (_, root))| {
                (!root
                    .children()
                    .iter()
                    .any(|n| n.kind() == "use_statement" && pending.contains_key(n.get("module"))))
                .then_some(pkg)
            })
            .collect::<Vec<_>>();
        if ready.is_empty() {
            break;
        }
        for pkg in ready {
            let (path, root) = pending.remove(pkg).unwrap();
            let mut report = Report::default();
            let names = index::collect(path, root, &mut Index::new(), &mut report, &libs, rules)
                .packages
                .remove(pkg)
                .unwrap_or_default();
            let mut symbols = report.imported_types;
            for sym in report
                .symbols
                .into_iter()
                .filter(|s| s.declaration && names.contains_key(&s.name))
            {
                symbols.insert(sym.name.clone(), sym);
            }
            let mut lib = Library {
                dedicated: dedicated(root),
                names,
                symbols,
                ..Default::default()
            };
            let mut listed = false;
            for (default, words) in root.children().into_iter().filter_map(export_list) {
                listed = true;
                lib.listed = true;
                lib.exports
                    .extend(words.text().split_whitespace().map(str::to_owned));
                for key in words
                    .text()
                    .split_whitespace()
                    .filter(|s| lib.names.contains_key(*s))
                {
                    lib.public.insert(key.into());
                    if default {
                        lib.defaults.insert(key.into());
                    }
                }
            }
            if lib.dedicated && !listed {
                lib.public
                    .extend(lib.names.keys().filter(|k| !k.starts_with('#')).cloned());
            }
            libs.insert(pkg.into(), lib);
        }
    }
    libs
}
pub(crate) fn uses<'a>(root: Expr<'a>, package: &'a str) -> impl Iterator<Item = Expr<'a>> {
    let mut pkg = "main";
    root.children().into_iter().filter(move |n| {
        if n.kind() == "package_statement" {
            pkg = n.get("name");
        }
        pkg == package && n.kind() == "use_statement"
    })
}
pub(crate) fn imports(root: Expr<'_>, package: &str, libs: &Libraries, out: &mut Report) -> Names {
    let mut local = Names::new();
    for n in uses(root, package) {
        let module = n.get("module");
        let Some(lib) = libs.get(module) else {
            continue;
        };
        let qw = n.child("quoted_word_list");
        if dedicated(root) && !root.contracts().is_some_and(|c| !c.terms.is_empty()) && qw.is_some()
        {
            out.emit(
                n.span(),
                "InvalidLibrary",
                "runtime type libraries must be self-contained",
            );
            continue;
        }
        let keys = if let Some(q) = qw {
            q.get("content").split_whitespace().collect::<Vec<_>>()
        } else if n.text().trim_end_matches(';').trim_end().ends_with(module) {
            lib.defaults.iter().map(String::as_str).collect()
        } else {
            vec![]
        };
        let mut bind = |key: &str, name: String| {
            if local.contains_key(&name) {
                if !name.contains("::") {
                    out.emit(
                        n.span(),
                        "DuplicateDefinition",
                        format!("duplicate type {name}"),
                    )
                }
                return;
            }
            local.insert(name.clone(), lib.names[key].clone());
            if let Some(s) = lib.symbols.get(key) {
                let sym = Symbol {
                    name: name.clone(),
                    declaration: false,
                    ..s.clone()
                };
                out.package_types
                    .entry(package.into())
                    .or_default()
                    .insert(name.clone(), sym.clone());
                out.imported_types.insert(name, sym);
            }
        };
        for key in &lib.public {
            bind(key, format!("{module}::{key}"))
        }
        for key in keys.iter().filter(|k| lib.public.contains(**k)) {
            bind(key, (*key).into())
        }
        for key in keys {
            if !lib.public.contains(key)
                && (lib.dedicated
                    || lib.names.contains_key(key)
                    || lib.listed && !lib.exports.contains(key))
            {
                out.blocked_imports
                    .insert((n.span().start, key.to_string()));
                out.emit(
                    qw.unwrap_or(n).span(),
                    "InvalidType",
                    format!("no exported symbol {module}::{key}"),
                )
            }
        }
    }
    local
}

pub(crate) fn literal(n: Expr<'_>) -> Option<&str> {
    let s = n.text();
    match n.kind() {
        "autoquoted_bareword" => Some(s),
        "string_literal" | "interpolated_string_literal"
            if s.len() >= 2
                && (s.starts_with('\'') && s.ends_with('\'')
                    || s.starts_with('"') && s.ends_with('"') && !s.contains(['$', '@']))
                && !s.contains('\\') =>
        {
            Some(&s[1..s.len() - 1])
        }
        _ => None,
    }
}
pub(crate) fn valid_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_uppercase())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && signature::value(name, &Names::new()).is_err()
}

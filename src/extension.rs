//! Read-only interface to type libraries. Never load a Perl module here.
use crate::{
    Document, Report,
    index::{self, Index},
    signature,
    syntax::Expr,
    types::Bindings,
};
use std::collections::BTreeMap;

pub(crate) type Libraries = BTreeMap<String, Bindings>;
pub(crate) fn library(root: Expr<'_>) -> Option<&str> {
    let mut pkg = "main";
    for n in root.children() {
        match n.kind() {
            "package_statement" => pkg = n.get("name"),
            "use_statement" if n.get("module") == "Typist::Library" => return Some(pkg),
            _ => {}
        }
    }
    None
}

// Libraries are leaves. Collect their public types before analyzing consumers,
// independent of directory order and without recursive module loading.
pub(crate) fn exports(docs: &BTreeMap<String, Document>, rules: &crate::rules::Rules) -> Libraries {
    let mut libs = Libraries::new();
    for (path, doc) in docs {
        let root = doc.root();
        if let Some(pkg) = library(root) {
            let names = index::collect(
                path,
                root,
                &mut Index::new(),
                &mut Report::default(),
                &Libraries::new(),
                rules,
            )
            .names;
            libs.insert(pkg.to_owned(), names);
        }
    }
    libs
}
pub(crate) fn imports(root: Expr<'_>, libs: &Libraries, out: &mut Report) -> Bindings {
    let mut local = Bindings::new();
    for n in root
        .children()
        .into_iter()
        .filter(|n| n.kind() == "use_statement")
    {
        let Some(exports) = libs.get(n.get("module")) else {
            continue;
        };
        let Some(qw) = n.child("quoted_word_list") else {
            continue;
        };
        if library(root).is_some() {
            out.emit(
                n.span(),
                "InvalidLibrary",
                "type libraries must be self-contained",
            );
            continue;
        }
        for key in qw.get("content").split_whitespace() {
            match exports.get(key) {
                Some(t) if !local.contains_key(key) => {
                    local.insert(key.into(), t.clone());
                }
                Some(_) => out.emit(
                    qw.span(),
                    "DuplicateDefinition",
                    format!("duplicate type {key}"),
                ),
                None => out.emit(qw.span(), "InvalidType", format!("no exported type {key}")),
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
        && !matches!(name, "ArrayRef" | "HashRef")
        && signature::value(name, &Bindings::new()).is_err()
}

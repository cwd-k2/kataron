//! Resolve static Exporter defaults without loading a Perl module.
use super::*;
use crate::Symbol;
use std::collections::BTreeMap;
// These prefixes cannot occur in a qualified Perl symbol.
pub(crate) fn module_dependency(module: &str) -> String {
    format!("#module:{module}")
}
pub(crate) fn type_dependency(qualified: &str) -> String {
    format!("#type:{qualified}")
}
pub(crate) fn default_dependency(module: &str) -> String {
    format!("#defaults:{module}")
}

pub(crate) fn workspace_defaults(
    docs: &BTreeMap<String, crate::Document>,
    defined: impl std::ops::Fn(&str) -> bool,
) -> BTreeMap<String, Vec<String>> {
    let mut exports = BTreeMap::new();
    for (path, doc) in crate::source::providers(docs) {
        exports.extend(defaults(
            doc.root(),
            &defined,
            crate::source::is_interface(path),
        ));
    }
    exports
}
fn defaults(
    root: Expr<'_>,
    defined: &impl std::ops::Fn(&str) -> bool,
    interface: bool,
) -> BTreeMap<String, Vec<String>> {
    let mut package = "main";
    let mut exports = BTreeMap::new();
    let mut exporter = false;
    for n in root.children() {
        match n.kind() {
            "package_statement" => {
                package = n.get("name");
                exporter = false;
            }
            "use_statement" if n.get("module") == crate::stdlib::dispatch::DISPATCH.exporter => {
                exporter = true
            }
            "expression_statement" if exporter || interface => {
                if let Some((default, words)) = extension::export_list(n) {
                    if !default {
                        // An explicit opt-in list in a .pt without @EXPORT
                        // also clears defaults inherited from the implementation.
                        if interface {
                            exports.entry(package.into()).or_default();
                        }
                        continue;
                    }
                    let names = words
                        .text()
                        .split_whitespace()
                        .filter(|s| defined(&qualify(package, s)))
                        .map(String::from)
                        .collect();
                    exports.insert(package.into(), names);
                }
            }
            _ => {}
        }
    }
    exports
}
pub(crate) fn links(
    path: &str,
    doc: &crate::Document,
    idx: &super::lookup::Lookup<'_>,
    out: &mut Report,
) {
    let root = doc.root();
    let mut defs = BTreeMap::<&str, BTreeMap<String, Symbol>>::new();
    super::scopes::register_scopes(doc, path, out);
    if let Some(contracts) = root.contracts() {
        for s in out.symbols.iter().filter(|s| {
            s.declaration
                && s.def.file == path
                && contracts
                    .terms
                    .values()
                    .any(|(r, _, _)| r.contains(&s.span.start))
        }) {
            if !out.scopes.contains_key(&s.span.start) {
                defs.entry(doc.package_at(s.span.start))
                    .or_default()
                    .insert(s.name.clone(), s.clone());
            }
        }
    }
    let mut scoped = BTreeMap::<String, Vec<Symbol>>::new();
    let mut declared = std::collections::BTreeSet::new();
    for symbol in out.symbols.iter().filter(|s| s.declaration) {
        declared.insert(symbol.span.start);
        if out.scopes.contains_key(&symbol.span.start) && !symbol.name.starts_with(['$', '@', '%'])
        {
            scoped
                .entry(symbol.name.clone())
                .or_default()
                .push(symbol.clone());
        }
    }
    let lookup = |pkg: &str, name: &str| {
        defs.get(pkg)
            .and_then(|d| d.get(name))
            .or_else(|| out.package_types.get(pkg)?.get(name))
    };
    for (package, n) in root.module_items() {
        let (module, content) = match n.kind() {
            "use_statement" => {
                let module = n.get("module");
                idx.read_module(module);
                let imports = extension::import_list(n);
                if imports.is_none() {
                    idx.read_defaults(module);
                }
                (module, imports)
            }
            _ => (
                package,
                extension::export_list(n).map(|(_, words)| extension::words(words)),
            ),
        };
        for (word, span) in content.into_iter().flatten() {
            let start = span.start;
            let key = if n.kind() == "use_statement" {
                qualify(module, word)
            } else {
                word.into()
            };
            if n.kind() == "use_statement" {
                idx.read_type(&key);
            }
            if out
                .blocked_imports
                .contains(&(n.span().start, word.to_string()))
            {
                continue;
            }
            if let Some(s) = lookup(package, &key) {
                out.symbols.push(Symbol {
                    name: word.into(),
                    span: start..start + word.len(),
                    declaration: false,
                    ..s.clone()
                })
            } else if let Some(f) = idx.get(&qualify(module, word)) {
                out.symbols.push(crate::Symbol {
                    name: word.into(),
                    ty: Fn(Box::new(f.sig.clone())),
                    span: start..start + word.len(),
                    def: f.def.clone(),
                    declaration: false,
                })
            }
        }
    }
    // An explicit import also exposes qualified names. Read these
    // from annotation tokens, including lower-case package names.
    for span in doc.contract_names() {
        let pos = span.start;
        let word = &doc.text[span.clone()];
        if (word.contains("::") || doc.text[span.end..].trim_start().starts_with("::"))
            && let Some(name) = crate::signature::contract::qualified_prefix(&doc.text[pos..])
        {
            idx.read_type(&name);
        }
        if doc.contract_label(span.end) || declared.contains(&pos) {
            continue;
        }
        let binder = scoped
            .get(word)
            .into_iter()
            .flatten()
            .filter(|s| out.scopes[&s.span.start].contains(&pos))
            .min_by_key(|s| out.scopes[&s.span.start].len());
        let Some(s) = binder.or_else(|| lookup(doc.package_at(pos), word)) else {
            continue;
        };
        out.symbols.push(Symbol {
            span,
            declaration: false,
            ..s.clone()
        });
    }
}

//! Resolve static Exporter defaults without loading a Perl module.
use super::*;
use crate::Symbol;
pub(crate) fn defaults(root: Expr<'_>, index: &Index) -> BTreeMap<String, Vec<String>> {
    let mut package = "main";
    let mut exports = BTreeMap::new();
    let mut exporter = false;
    for n in root.children() {
        match n.kind() {
            "package_statement" => {
                package = n.get("name");
                exporter = false;
            }
            "use_statement" if n.get("module") == "Exporter" => exporter = true,
            "expression_statement" if exporter => {
                if let Some((true, words)) = extension::export_list(n) {
                    let names = words
                        .text()
                        .split_whitespace()
                        .filter(|s| index.contains_key(&qualify(package, s)))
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
pub(crate) fn links(path: &str, doc: &crate::Document, idx: &Index, out: &mut Report) {
    let root = doc.root();
    let mut package = "main";
    let mut defs = out.package_types.clone();
    doc.register_scopes(path, out);
    if let Some(contracts) = root.contracts() {
        for s in out.symbols.iter().filter(|s| {
            s.declaration
                && s.def.file == path
                && contracts
                    .terms
                    .values()
                    .any(|(r, _, _)| r.contains(&s.span.start))
        }) {
            if !matches!(s.ty, Var(_)) {
                defs.entry(doc.package_at(s.span.start).into())
                    .or_default()
                    .insert(s.name.clone(), s.clone());
            }
        }
    }
    for n in root.children() {
        let (module, content) = match n.kind() {
            "package_statement" => {
                package = n.get("name");
                continue;
            }
            "use_statement" => (
                n.get("module"),
                n.child("quoted_word_list").and_then(|q| q.field("content")),
            ),
            _ => (package, extension::export_list(n).map(|(_, words)| words)),
        };
        let Some(content) = content else { continue };
        let mut start = content.span().start;
        for word in content.text().split_whitespace() {
            if let Some(i) = doc.text[start..].find(word) {
                start += i
            }
            let key = if n.kind() == "use_statement" {
                qualify(module, word)
            } else {
                word.into()
            };
            if out
                .blocked_imports
                .contains(&(n.span().start, word.to_string()))
            {
                start += word.len();
                continue;
            }
            if let Some(s) = defs.get(package).and_then(|d| d.get(&key)) {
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
            start += word.len();
        }
    }
    for (span, _) in doc.contract_tokens() {
        let pos = span.start;
        let word = &doc.text[span.clone()];
        let suffix = doc.text[span.end..].trim_start();
        if suffix.starts_with(':') && !suffix.starts_with("::") {
            continue;
        }
        let binder = out
            .symbols
            .iter()
            .filter(|s| {
                s.declaration && s.name == word && matches!(s.ty, Var(_)) && out.visible(s, pos)
            })
            .min_by_key(|s| {
                out.scopes
                    .get(&s.span.start)
                    .map_or(usize::MAX, |r| r.len())
            });
        let Some(s) = binder.or_else(|| defs.get(doc.package_at(pos))?.get(word)) else {
            continue;
        };
        if s.def.file == path && pos == s.span.start {
            continue;
        }
        out.symbols.push(Symbol {
            span,
            declaration: false,
            ..s.clone()
        });
    }
}

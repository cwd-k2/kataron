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
    let mut defs = out.imported_types.clone();
    if let Some(contracts) = root.contracts() {
        for s in out.symbols.iter().filter(|s| {
            s.declaration
                && s.def.file == path
                && contracts
                    .terms
                    .values()
                    .any(|(r, _, _)| r.contains(&s.span.start))
        }) {
            defs.insert(s.name.clone(), s.clone());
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
            if let Some(s) = defs.get(&key) {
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
    let Some(contracts) = root.contracts() else {
        return;
    };
    if defs.is_empty() {
        return;
    }
    for region in &contracts.regions {
        let mut rest = &doc.text[region.clone()];
        while let Some(i) = rest.find(|c: char| c.is_ascii_alphabetic() || c == '_') {
            rest = &rest[i..];
            let pos = region.end - rest.len();
            let len = rest
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .unwrap_or(rest.len());
            let mut len = len;
            while rest[len..].starts_with("::") {
                len += 2;
                len += rest[len..]
                    .bytes()
                    .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                    .count();
            }
            let word = &rest[..len];
            rest = &rest[len..];
            let Some(s) = defs.get(word) else { continue };
            if (s.def.file == path && pos == s.span.start)
                || doc.text[..pos].ends_with('$')
                || doc.text[pos + word.len()..].trim_start().starts_with(':')
            {
                continue;
            }
            out.symbols.push(crate::Symbol {
                span: pos..pos + word.len(),
                declaration: false,
                ..s.clone()
            })
        }
    }
}

//! Semantic editor features over parsed source and analysis reports.
mod fields;
pub mod highlight;
use crate::{Document, Location, Report, Symbol, types::Ty};
pub use fields::{FieldGroup, FieldSite};

pub(crate) fn register_scopes(doc: &Document, path: &str, out: &mut Report) {
    let root = doc.root();
    let mut todo = vec![(root, 0..doc.text.len())];
    let mut regions = vec![];
    while let Some((n, mut scope)) = todo.pop() {
        if matches!(
            n.kind(),
            "block"
                | "block_statement"
                | "subroutine_declaration_statement"
                | "anonymous_subroutine_expression"
        ) {
            scope = n.span();
        }
        if let Some(h) = n.header() {
            regions.push((scope.clone(), h.binders.clone()))
        }
        if matches!(n.kind(), "scalar" | "array" | "hash") {
            let span = n.span();
            out.scopes.insert(span.start, span.start..scope.end);
        }
        todo.extend(n.children().into_iter().map(|child| (child, scope.clone())));
    }
    let Some(c) = root.contracts() else { return };
    for (span, text, _) in c.terms.values() {
        if let Some((head, _)) = text.split_once('=')
            && let Some((_, list)) = head.split_once('<')
            && let Some((list, _)) = list.rsplit_once('>')
        {
            regions.push((span.clone(), vec![list.into()]))
        }
    }
    for (scope, groups) in regions {
        let mut start = scope.start;
        for group in groups {
            for item in crate::signature::parts(&group, ",") {
                let Some((name, _)) = item.split_once(':') else {
                    continue;
                };
                let name = name.trim();
                if name.is_empty() {
                    continue;
                }
                let Some(index) =
                    doc.text[start..scope.end]
                        .match_indices(name)
                        .find_map(|(i, _)| {
                            let at = start + i;
                            (doc.text[..at].trim_end().ends_with(['<', ','])
                                && doc.text[at + name.len()..].trim_start().starts_with(':'))
                            .then_some(at)
                        })
                else {
                    continue;
                };
                let span = index..index + name.len();
                start = span.end;
                out.scopes.insert(index, scope.clone());
                out.symbols.push(Symbol {
                    name: name.to_string(),
                    ty: Ty::Var(name.into()),
                    declaration: true,
                    span: span.clone(),
                    def: Location {
                        file: path.into(),
                        span,
                    },
                });
            }
        }
    }
}

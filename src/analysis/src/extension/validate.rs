//! Validate the restricted .pt surface using the same nodes and headers as .pm.
use crate::stdlib::dispatch::{DISPATCH, Directive};
use crate::syntax::{Document, Expr};
use crate::{Report, extension, index};

// An optional marker describes arity only. Never evaluate a Perl default.
fn valid_parameters(n: Expr<'_>) -> bool {
    let mut optional = false;
    for param in index::params(n) {
        if let Some(default) = param.field("default") {
            if default.text() != "undef" {
                return false;
            }
            optional = true;
        } else if optional && param.kind() == "mandatory_parameter" {
            return false;
        }
    }
    true
}

fn declaration(n: Expr<'_>) -> bool {
    match n.kind() {
        "subroutine_declaration_statement" => {
            n.field("body").is_none()
                && n.field("name")
                    .is_some_and(|v| crate::source::identifier(v.text()))
                && n.header()
                    .is_some_and(|h| h.result.is_some() && h.args.iter().all(Option::is_some))
                && valid_parameters(n)
        }
        "expression_statement" if n.declaration() => n
            .contracts()
            .and_then(|c| c.terms.get(&n.span().start))
            .is_some_and(|(_, text, h)| {
                index::classes::is_contract(text)
                    || text.strip_prefix("impl").is_some_and(|s| {
                        s.split_once('=').is_some_and(|(_, rhs)| {
                            let rhs = rhs.trim();
                            rhs == "auto_prove()"
                                || rhs == "axiom()"
                                || rhs.starts_with("axiom() where ")
                                || crate::source::identifier(rhs)
                        })
                    })
                    || text.strip_prefix("def").is_some_and(|s| {
                        let lhs = h
                            .body
                            .map(|at| &text[3..at])
                            .or_else(|| s.split_once('=').map(|(lhs, _)| lhs));
                        lhs.and_then(|raw| index::contract::head(raw.trim(), h).ok())
                            .is_some_and(|(name, params, tail)| {
                                crate::source::identifier(name)
                                    && (tail.is_empty()
                                        || tail.starts_with('(')
                                        || tail.strip_prefix(':').is_some_and(|k| {
                                            matches!(
                                                k.trim(),
                                                "Type"
                                                    | "Int"
                                                    | "Bool"
                                                    | "Str"
                                                    | "Seq<Type>"
                                                    | "Rule"
                                                    | "Goal"
                                                    | "Prop"
                                                    | "Kind"
                                                    | "Effect"
                                                    | "Effect -> Effect"
                                            ) || k.ends_with("-> Prop")
                                                || (!params.is_empty()
                                                    && params.iter().all(|s| s.starts_with('?')))
                                                || s.split_once('=').is_some_and(|(_, rhs)| {
                                                    matches!(rhs.trim(), "axiom()" | "auto_prove()")
                                                        || rhs
                                                            .trim()
                                                            .starts_with("subtype_transitive(")
                                                })
                                                || crate::signature::contract::arity(k.trim())
                                                    .is_some()
                                        }))
                            })
                    })
            }),
        "expression_statement" => extension::export_list(n).is_some(),
        _ => false,
    }
}

fn literal_use(n: Expr<'_>) -> bool {
    if matches!(
        DISPATCH.directive(n.get("module")),
        Some(Directive::StringOverload(_))
    ) {
        return index::hierarchy::overload::declaration(n);
    }
    extension::import_values(n).iter().all(|v| {
        v.text() == "()" || v.kind() == "quoted_word_list" || extension::literal(*v).is_some()
    })
}

pub(crate) fn validate(doc: &Document, out: &mut Report) {
    let root = doc.root();
    root.report_errors(|span, message| out.emit(span, "Syntax", message));
    let mut package = false;
    for n in root.children() {
        match n.kind() {
            "comment" | "pod" | "use_version_statement" => {}
            "package_statement" if !package && n.child("block").is_none() => package = true,
            "use_statement" if literal_use(n) => {}
            _ if package && declaration(n) => {}
            _ => out.emit(
                n.span(),
                "InvalidInterface",
                "expected one package, literal imports/exports, static definitions and implementations or fully typed bodyless subs in .pt",
            ),
        }
    }
    if !package {
        out.emit(
            0..0,
            "InvalidInterface",
            "a .pt interface needs a package declaration",
        );
    }
}

/// Syntax and declaration surface only. Imports are linked by the workspace.
pub fn validate_interface(doc: &Document) -> crate::Report {
    let mut report = crate::Report::default();
    validate(doc, &mut report);
    report
}

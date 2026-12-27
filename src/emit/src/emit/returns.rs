//! Result guards live on the original CV's exit edges. In particular an
//! early return in eval or a nested sub belongs to a different frame.
use crate::edits::Edits;
use kataron::syntax::Expr;

pub(super) fn guard(edits: &mut Edits, body: Expr<'_>, check: String, tuple: bool) {
    let mut pending = body.children();
    guard_value(edits, body, &check, tuple);
    while let Some(node) = pending.pop() {
        match node.kind() {
            "subroutine_declaration_statement"
            | "anonymous_subroutine_expression"
            | "eval_expression"
            | "phase_statement" => continue,
            "sort_expression" | "indirect_object" => {
                pending.extend(
                    node.children()
                        .into_iter()
                        .filter(|child| child.kind() != "block"),
                );
                continue;
            }
            "return_expression" => {
                if let Some(value) = node.first() {
                    guard_value(edits, value, &check, tuple);
                } else {
                    edits.at(node.span().end, format!(" {check})"));
                }
            }
            _ => {}
        }
        pending.extend(node.children());
    }
}

fn guard_value(edits: &mut Edits, value: Expr<'_>, check: &str, tuple: bool) {
    // Descend only through constructs that propagate the caller's context.
    // Keep conditions, declarations, and stateful statements in one place.
    let mut values = vec![value];
    while let Some(value) = values.pop() {
        match value.without_hashref_plus().kind() {
            "return_expression" => continue, // handled by the exit walk
            "block" => {
                if let Some(last) = value
                    .children()
                    .into_iter()
                    .rev()
                    .find(|n| !n.declaration())
                {
                    values.push(last);
                } else {
                    edits.at(value.span().end - 1, format!("; {check}) "));
                }
                continue;
            }
            "label" => {
                if let Some(stmt) = value.children().last().copied() {
                    values.push(stmt);
                    continue;
                }
            }
            "expression_statement" if value.children().len() == 1 => {
                values.extend(value.first());
                continue;
            }
            "do_expression" => {
                if let Some(block) = value.child("block") {
                    values.push(block);
                    continue;
                }
            }
            "conditional_expression" => {
                if let (Some(yes), Some(no)) =
                    (value.field("consequent"), value.field("alternative"))
                {
                    values.extend([yes, no]);
                    continue;
                }
            }
            "conditional_statement" | "elsif" => {
                if let Some(block) = value.field("block")
                    && let Some(other) = value
                        .child("elsif")
                        .or_else(|| value.child("else")?.field("block"))
                {
                    values.extend([block, other]);
                    continue;
                }
            }
            // These operands have a fixed scalar result. In particular a
            // closure must retain a single compiled body and lexical pad.
            "scalar"
            | "number"
            | "boolean"
            | "undef_expression"
            | "string_literal"
            | "interpolated_string_literal"
            | "anonymous_subroutine_expression"
            | "anonymous_array_expression"
            | "anonymous_hash_expression"
            | "postinc_expression"
            | "preinc_expression"
            | "refgen_expression" => {
                edits.wrap(value.span(), format!(" {check}, ("), "))");
                continue;
            }
            _ => {}
        }
        let check = check.to_owned();
        edits.transform(value.span(), move |text, line| {
            contextual(&check, text, line, tuple)
        });
    }
}

// Function arguments force list context. Select the caller's actual
// context before evaluation, including void calls. Only one arm runs.
// Restore logical line numbers on multiline alternatives.
fn contextual(check: &str, text: &str, line: usize, tuple: bool) -> String {
    let again = if text.contains('\n') {
        format!("\n#line {line}\n")
    } else {
        String::new()
    };
    if tuple {
        return format!(" (wantarray ? {check}, do {{ {text} }}) : do {{ {again}{text} }}) ");
    }
    format!(
        " (!defined(wantarray) ? do {{ {text} }} : {check}, (wantarray ? do {{ {again}{text} }} : scalar do {{ {again}{text} }}))) "
    )
}

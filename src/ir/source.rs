use super::{Inst, Op};
use crate::syntax::Expr;

pub(super) fn lower(n: Expr<'_>) -> Inst<'_> {
    let mut inputs = vec![];
    let op = match n.kind() {
        "block" | "block_statement" => {
            for statement in n.children().into_iter().filter(|s| !s.declaration()) {
                let expr = if statement.kind() == "expression_statement" {
                    match statement.children().as_slice() {
                        [only] => *only,
                        _ => statement,
                    }
                } else {
                    statement
                };
                inputs.push(expr);
            }
            Op::Block
        }
        "unary_expression"
            if n.get("operator") == "+"
                && n.first()
                    .is_some_and(|v| v.kind() == "anonymous_hash_expression") =>
        {
            return lower(n.first().unwrap());
        }
        "anonymous_hash_expression" | "anonymous_array_expression" => {
            inputs = n.first().map_or_else(Vec::new, Expr::list);
            if n.kind() == "anonymous_hash_expression" {
                Op::HashRef
            } else {
                Op::ArrayRef
            }
        }
        "number" => Op::Number(n.text()),
        "scalar" => Op::Read(n.text()),
        "string_literal" | "interpolated_string_literal" | "autoquoted_bareword" | "bareword" => {
            let text = n.text();
            let literal = match text.as_bytes() {
                [q @ (b'\'' | b'"'), .., end] if q == end => &text[1..text.len() - 1],
                _ => text,
            };
            Op::String(literal)
        }
        "boolean" | "boolean_literal" => Op::Bool(n.text() == "true"),
        "undef_expression" => Op::Undef,
        "logical_not_expression" | "unary_expression" => {
            inputs.extend(n.first());
            Op::Unary(n.get("operator"))
        }
        "function_call_expression"
        | "ambiguous_function_call_expression"
        | "func0op_call_expression" => {
            inputs = n.field("arguments").map_or_else(Vec::new, Expr::list);
            Op::Call(n.get("function"))
        }
        "func1op_call_expression" => {
            inputs = n.children();
            Op::Builtin(n.get("function"))
        }
        "binary_expression"
        | "equality_expression"
        | "relational_expression"
        | "lowprec_logical_expression"
        | "assignment_expression" => {
            inputs.extend(n.field("left"));
            inputs.extend(n.field("right"));
            // An argumentless named unary operator takes the following
            // unary plus expression as its operand. Explicit () ends it.
            if let [left, right] = inputs.as_slice() {
                if n.get("operator") == "+"
                    && left.kind() == "func1op_call_expression"
                    && left.text() == left.get("function")
                    && left.first().is_none()
                {
                    return Inst {
                        op: Op::Builtin(left.get("function")),
                        inputs: vec![*right],
                    };
                }
            }
            if n.kind() == "assignment_expression" {
                Op::Assign(n.get("operator"))
            } else {
                Op::Binary(n.get("operator"))
            }
        }
        "variable_declaration" => Op::Declare,
        "return_expression" => {
            inputs = n.first().map_or_else(Vec::new, Expr::list);
            Op::Return
        }
        "conditional_statement"
        | "postfix_conditional_expression"
        | "conditional_expression"
        | "elsif" => {
            let Some(cond) = n.field("condition") else {
                return Inst {
                    op: Op::Source,
                    inputs,
                };
            };
            let post = n.kind() == "postfix_conditional_expression";
            inputs.push(cond);
            inputs.extend(
                n.field("block")
                    .or_else(|| n.field("consequent"))
                    .or_else(|| n.first()),
            );
            inputs.extend(
                n.field("alternative")
                    .or_else(|| n.child("elsif"))
                    .or_else(|| n.child("else").and_then(|e| e.field("block"))),
            );
            if n.kind() == "conditional_expression" {
                Op::Select
            } else {
                let inverted = if post {
                    n.first().is_some_and(|x| {
                        n.text()
                            .get(x.span().end - n.span().start..)
                            .is_some_and(|rest| rest.trim_start().starts_with("unless"))
                    })
                } else {
                    n.text().starts_with("unless")
                };
                Op::Branch {
                    inverted,
                    statement: !post,
                }
            }
        }
        _ => Op::Source,
    };
    Inst { op, inputs }
}

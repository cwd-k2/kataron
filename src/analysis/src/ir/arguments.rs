//! Perl parameter prologues consume either one @_ slot or the remaining
//! list. Interpret the same lowered calls that the body checker evaluates.
use super::{Op, source::lower};
use crate::syntax::Expr;

fn ungroup(mut n: Expr<'_>) -> Expr<'_> {
    while n.kind() == "parenthesized_expression"
        && let Some(inner) = n.first()
    {
        n = inner;
    }
    n
}

pub(crate) fn is_arguments(n: Expr<'_>) -> bool {
    let n = ungroup(n);
    n.kind() == "array" && n.text() == "@_"
}

fn shift(n: Expr<'_>) -> bool {
    let call = lower(ungroup(n));
    matches!(call.op, Op::Builtin("shift") | Op::Call("CORE::shift"))
        && match call.inputs.as_slice() {
            [] => true,
            [array] => is_arguments(*array),
            _ => false,
        }
}

fn declaration(stmt: Expr<'_>) -> Option<(Expr<'_>, Expr<'_>)> {
    if stmt.kind() != "expression_statement" {
        return None;
    }
    let assign = lower(stmt.first()?);
    let [left, right] = assign.inputs.as_slice() else {
        return None;
    };
    (assign.op == Op::Assign("=") && left.kind() == "variable_declaration")
        .then_some((*left, ungroup(*right)))
}

#[derive(Default)]
pub(crate) struct ParameterSetup<'a> {
    pub vars: Vec<Expr<'a>>,
    pub statements: usize,
}

impl<'a> ParameterSetup<'a> {
    pub fn single_shift(stmt: Expr<'a>) -> Option<Expr<'a>> {
        let (left, right) = declaration(stmt)?;
        Self::shift_target(left, right)
    }

    fn shift_target(left: Expr<'a>, right: Expr<'_>) -> Option<Expr<'a>> {
        let [var] = *left.children().as_slice() else {
            return None;
        };
        (var.kind() == "scalar" && shift(right)).then_some(var)
    }

    pub fn read(n: Expr<'a>) -> Self {
        let mut setup = Self::default();
        let Some(body) = n.field("body") else {
            return setup;
        };
        for stmt in body.children() {
            let Some((left, right)) = declaration(stmt) else {
                break;
            };
            if let Some(var) = Self::shift_target(left, right) {
                setup.vars.push(var);
                setup.statements += 1;
                continue;
            }
            if left.field("variable").is_none()
                && (is_arguments(right)
                    || matches!(right.list().as_slice(), [head,tail] if shift(*head) && is_arguments(*tail)))
            {
                setup.vars.extend(
                    left.children()
                        .into_iter()
                        .take_while(|v| matches!(v.kind(), "scalar" | "undef_expression")),
                );
                setup.statements += 1;
            }
            break;
        }
        setup
    }
}

//! Perl parameter prologues consume either one @_ slot or the remaining
//! list. Interpret the same lowered calls that the body checker evaluates.
use super::{Op, source::lower};
use crate::syntax::Expr;

pub(crate) fn ungroup(mut n: Expr<'_>) -> Expr<'_> {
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

    // Match only an exit on an undefined input. A block must have a
    // single return and no alternative, just like the postfix form.
    pub fn defined_guard(&self, program: &super::Program<'_>, first: Expr<'_>) -> Option<usize> {
        let guard = program.instruction(first);
        let Op::Branch {
            inverted,
            statement,
        } = guard.op
        else {
            return None;
        };
        let [test, exit] = guard.inputs.as_slice() else {
            return None;
        };
        let exit = if statement {
            let block = program.instruction(*exit);
            let [only] = block.inputs.as_slice() else {
                return None;
            };
            *only
        } else {
            *exit
        };
        if exit.kind() != "return_expression"
            || exit.first().is_some_and(|e| e.kind() != "undef_expression")
        {
            return None;
        }
        let condition = program.instruction(*test);
        let check = if inverted {
            condition
        } else {
            let (Op::Unary("!" | "not"), [inner]) = (condition.op, condition.inputs.as_slice())
            else {
                return None;
            };
            program.instruction(*inner)
        };
        let [var] = check.inputs.as_slice() else {
            return None;
        };
        if check.op != Op::Builtin("defined") || var.kind() != "scalar" {
            return None;
        }
        self.vars
            .iter()
            .rposition(|v| program.binding(*v) == program.binding(*var))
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

// Reject any prologue, conditional call or additional argument. A shift,
// local assignment or argument expression may change slot identities.
impl super::Program<'_> {
    pub(crate) fn forwarding_call<'s>(&'s self, block: Expr<'s>) -> Option<&'s str> {
        let body = self.instruction(block);
        let [only] = body.inputs.as_slice() else {
            return None;
        };
        let expr = self.instruction(*only);
        let call = match (expr.op, expr.inputs.as_slice()) {
            (Op::Return, [value]) => self.instruction(*value),
            _ => expr,
        };
        match (call.op, call.inputs.as_slice()) {
            (Op::Call(name), [value]) if is_arguments(*value) => Some(name),
            _ => None,
        }
    }
}

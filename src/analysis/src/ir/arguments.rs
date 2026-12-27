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

/// A unary plus or grouping can wrap a reference. Preserve parentheses
/// around a list, which supply the shape of a hash or array initializer.
pub(crate) fn value_site(mut n: Expr<'_>) -> Expr<'_> {
    while let Some(inner) = n.first() {
        match n.kind() {
            "unary_expression" if n.get("operator") == "+" => (),
            "parenthesized_expression" if inner.kind() != "list_expression" => (),
            _ => break,
        }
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
    matches!(
        call.op.evaluation(),
        Some(crate::stdlib::Evaluation::Remove(crate::stdlib::Removal {
            front: true,
            ..
        }))
    ) && match call.inputs.as_slice() {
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
    pub tail: Option<Expr<'a>>,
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
        if !matches!(
            check.op.evaluation(),
            Some(crate::stdlib::Evaluation::Probe { defined: true })
        ) || var.kind() != "scalar"
        {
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
            if is_arguments(right)
                && let Some(tail) = left.field("variable")
                && matches!(tail.kind(), "array" | "hash")
            {
                setup.tail = Some(tail);
                setup.statements += 1;
                break;
            }
            if left.field("variable").is_none()
                && (is_arguments(right)
                    || matches!(right.list().as_slice(), [head,tail] if shift(*head) && is_arguments(*tail)))
            {
                let vars = left.children();
                let fixed = vars
                    .iter()
                    .take_while(|v| matches!(v.kind(), "scalar" | "undef_expression"))
                    .count();
                setup.vars.extend_from_slice(&vars[..fixed]);
                if let [last] = &vars[fixed..]
                    && matches!(last.kind(), "array" | "hash")
                {
                    setup.tail = Some(*last);
                }
                setup.statements += 1;
            }
            break;
        }
        setup
    }
}

// A single tail call may bind captured scalars or constants before
// forwarding untouched @_. Calls, assignments and spreads may change
// either the length or the identity of the forwarded slots.
impl super::Program<'_> {
    pub(crate) fn forwarding_call<'s>(&'s self, block: Expr<'s>) -> Option<(&'s str, usize)> {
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
            (Op::Call(name), [prefix @ .., rest])
                if is_arguments(*rest)
                    && prefix.iter().all(|v| {
                        matches!(
                            v.kind(),
                            "scalar" | "number" | "string_literal" | "undef_expression"
                        )
                    }) =>
            {
                Some((name, prefix.len()))
            }
            _ => None,
        }
    }
}

/// Exactly one value in list context. A logical operator takes its
/// left operand in scalar context and passes list context to the right.
pub(crate) fn single_value<'a>(mut n: Expr<'a>, known: impl Fn(Expr<'a>) -> bool) -> bool {
    let mut pending = Vec::new();
    loop {
        n = ungroup(n).without_hashref_plus();
        let single = match n.kind() {
            "scalar"
            | "arraylen"
            | "arraylen_deref_expression"
            | "number"
            | "undef_expression"
            | "boolean"
            | "boolean_literal"
            | "string_literal"
            | "interpolated_string_literal"
            | "autoquoted_bareword"
            | "anonymous_array_expression"
            | "anonymous_hash_expression"
            | "hash_element_expression"
            | "array_element_expression" => true,
            "refgen_expression" => n.first().is_some_and(|v| {
                matches!(
                    v.kind(),
                    "array"
                        | "scalar"
                        | "hash"
                        | "hash_element_expression"
                        | "array_element_expression"
                )
            }),
            "func1op_call_expression" => {
                crate::stdlib::candidate(n.get("function")).is_some_and(|b| {
                    b.plan.single_value
                        || matches!(b.plan.eval, crate::stdlib::Evaluation::Remove(_))
                }) || known(n)
            }
            "binary_expression" if matches!(n.get("operator"), "||" | "//" | "&&") => {
                let Some(rhs) = n.field("right") else {
                    return false;
                };
                n = rhs;
                continue;
            }
            "conditional_expression" => {
                let (Some(yes), Some(no)) = (n.field("consequent"), n.field("alternative")) else {
                    return false;
                };
                pending.push(no);
                n = yes;
                continue;
            }
            _ => known(n),
        };
        if !single {
            return false;
        }
        let Some(next) = pending.pop() else {
            return true;
        };
        n = next;
    }
}

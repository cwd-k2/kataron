//! Encode only executable forms that XS can identify after optimization.
use crate::{syntax::Expr, types::Ty};

#[derive(Clone, Copy)]
pub(super) enum Operand {
    Parameter(usize),
    Local(usize),
}
impl std::fmt::Display for Operand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parameter(i) => write!(f, "p{i}"),
            Self::Local(i) => write!(f, "l{i}"),
        }
    }
}

pub(super) fn encode(
    expr: Expr<'_>,
    result: &Ty,
    resolve: impl Fn(Expr<'_>) -> Option<Operand>,
) -> Option<String> {
    let operand = |e: Expr<'_>| match e.kind() {
        "scalar" => Some(resolve(e)?.to_string()),
        "number" => e
            .text()
            .parse::<u32>()
            .ok()
            .filter(|n| n.to_string() == e.text())
            .map(|n| format!("i{n}")),
        _ => None,
    };
    // Translate syntax to stock Perl op names. An arithmetic Int result
    // alone does not guarantee that Perl cannot promote it on overflow.
    Some(match expr.kind() {
        "scalar" | "number" => operand(expr)?,
        "logical_not_expression" | "unary_expression"
            if matches!(expr.get("operator"), "!" | "not") =>
        {
            format!("{} not", operand(expr.first()?)?)
        }
        "func1op_call_expression" if matches!(expr.get("function"), "length" | "defined") => {
            format!("{} {}", operand(expr.first()?)?, expr.get("function"))
        }
        "binary_expression" | "equality_expression" | "relational_expression" => {
            let op = match expr.get("operator") {
                "==" => "eq",
                "!=" => "ne",
                "<" => "lt",
                "<=" => "le",
                ">" => "gt",
                ">=" => "ge",
                "eq" => "seq",
                "ne" => "sne",
                "lt" => "slt",
                "le" => "sle",
                "gt" => "sgt",
                "ge" => "sge",
                "+" if *result == Ty::Num => "add",
                "-" if *result == Ty::Num => "subtract",
                "*" if *result == Ty::Num => "multiply",
                _ => return None,
            };
            format!(
                "{} {} {op}",
                operand(expr.field("left")?)?,
                operand(expr.field("right")?)?
            )
        }
        _ => return None,
    })
}

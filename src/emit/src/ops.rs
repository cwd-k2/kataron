//! Encode only executable forms that XS can identify after optimization.
use kataron::{
    ir::{Op, Program},
    syntax::Expr,
    types::Ty,
};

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
    program: &Program<'_>,
    expr: Expr<'_>,
    result: &Ty,
    resolve: impl Fn(Expr<'_>) -> Option<Operand>,
) -> Option<String> {
    let operand = |e: Expr<'_>| match program.instruction(e).op {
        Op::Read(_) => Some(resolve(e)?.to_string()),
        Op::Number(text) => text
            .parse::<u32>()
            .ok()
            .filter(|n| n.to_string() == text)
            .map(|n| format!("i{n}")),
        _ => None,
    };
    let ir = program.instruction(expr);
    Some(match (ir.op, ir.inputs.as_slice()) {
        (Op::Read(_) | Op::Number(_), []) => operand(expr)?,
        (Op::Unary("!" | "not"), [x]) => format!("{} not", operand(*x)?),
        (Op::Builtin(name @ ("defined" | "length")), [x]) => format!("{} {name}", operand(*x)?),
        (Op::Binary(symbol), [left, right]) => {
            // Arithmetic may promote on overflow, even for two Int operands.
            match symbol {
                "+" | "-" | "*" if *result == Ty::Num => {}
                "==" | "!=" | "<" | "<=" | ">" | ">=" | "eq" | "ne" | "lt" | "le" | "gt" | "ge" => {
                }
                _ => return None,
            }
            let op = kataron::ir::binary_name(symbol)?;
            format!("{} {} {op}", operand(*left)?, operand(*right)?)
        }
        _ => return None,
    })
}

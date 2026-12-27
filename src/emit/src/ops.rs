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
        (op, inputs) => {
            let code = kataron::ir::evidence_opcode(op, inputs.len(), result)?;
            match inputs {
                [x] => format!("{} {code}", operand(*x)?),
                [x, y] => {
                    format!("{} {} {code}", operand(*x)?, operand(*y)?)
                }
                _ => return None,
            }
        }
    })
}

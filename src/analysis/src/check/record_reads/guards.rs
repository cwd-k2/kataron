//! Only a literal exit can be replayed without evaluating more Perl.
//! Do not transfer the surviving condition across a store or another call.
use super::*;

impl<'a> Sources<'a> {
    pub(super) fn return_value<'s>(&self, mut site: Expr<'s>, block: bool) -> Option<Expr<'s>>
    where
        'a: 's,
    {
        if block {
            let body = self.program.instruction(site);
            let (Op::Block, [only]) = (body.op, body.inputs.as_slice()) else {
                return None;
            };
            site = *only;
        }
        let ret = self.program.instruction(site);
        match (ret.op, ret.inputs.as_slice()) {
            (Op::Return, [value]) => Some(*value),
            _ => None,
        }
    }

    fn constant(&self, n: Expr<'_>) -> Option<Ty> {
        match self.program.instruction(value_site(n)).op {
            Op::Number(text) => Some(expr::numeric::literal(text)),
            Op::Undef => Some(Undef),
            _ => None,
        }
    }

    pub(super) fn guard(
        &self,
        cond: Expr<'_>,
        mut continues_if: bool,
        exit: Expr<'_>,
        input: &mut Option<usize>,
    ) -> Option<FieldGuard> {
        let mut check = self.program.instruction(value_site(cond));
        if let (Op::Unary("!" | "not"), [operand]) = (check.op, check.inputs.as_slice()) {
            continues_if = !continues_if;
            check = self.program.instruction(value_site(*operand));
        }
        let test = match check.op.evaluation()? {
            crate::stdlib::Evaluation::Probe { defined: false } => FieldTest::Exists,
            crate::stdlib::Evaluation::Probe { defined: true } => FieldTest::Defined,
            _ => return None,
        };
        let [operand] = check.inputs.as_slice() else {
            return None;
        };
        let Source::Field(
            i,
            FieldRead {
                key,
                fallback: None,
            },
        ) = self.load(*operand)?
        else {
            return None;
        };
        if *input.get_or_insert(i) != i {
            return None;
        }
        Some(FieldGuard {
            key,
            test,
            continues_if,
            exit: self.constant(exit)?,
        })
    }

    pub(super) fn split_tail<'s>(
        &self,
        root: Expr<'s>,
        input: &mut Option<usize>,
        guards: &mut Vec<FieldGuard>,
    ) -> Option<Expr<'s>>
    where
        'a: 's,
    {
        let tail = self.program.instruction(value_site(root));
        let [cond, left, right] = tail.inputs.as_slice() else {
            return Some(root);
        };
        let (left, right) = match tail.op {
            Op::Select => (*left, *right),
            Op::Branch {
                inverted,
                statement: true,
            } => {
                let a = self.return_value(*left, true)?;
                let b = self.return_value(*right, true)?;
                if inverted { (b, a) } else { (a, b) }
            }
            _ => return Some(root),
        };
        let (exit, calculation, continues_if) = if self.constant(left).is_some() {
            (left, right, false)
        } else {
            (right, left, true)
        };
        guards.push(self.guard(*cond, continues_if, exit, input)?);
        Some(calculation)
    }
}

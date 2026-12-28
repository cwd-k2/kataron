//! Decide only a side-effect-free fragment on literal subjects. Never
//! interpret arbitrary Perl in the editor or use unknown facts as proof.
use super::*;
use crate::syntax::integer_literal;
use crate::types::reduction::{Action, Primitive, Program as StaticProgram, Value};

// Lower only observed literals, never arbitrary predicate source, to the
// same checked instructions as def. Do not splice values into expressions.
enum Subject<'a> {
    Literal(&'a str),
    Count(usize),
    Fields(BTreeMap<&'a str, isize>),
}

impl Subject<'_> {
    fn operand(&self, expr: &str, code: &mut StaticProgram) -> Option<usize> {
        let literal = |code: &mut StaticProgram, n| {
            code.emit(Action::Literal(Value::Int(Some(n))), vec![]).ok()
        };
        if let Some(rest) = expr.strip_prefix("$_")
            && let Some((op, right)) = rest.trim_start().split_at_checked(1)
            && let Some(f) = crate::stdlib::policy::integer_infix(op)
        {
            let Subject::Literal(text) = self else {
                return None;
            };
            let a = literal(code, integer_literal(text)?)?;
            let b = literal(code, integer_literal(right.trim())?)?;
            let callee = code
                .emit(Action::Literal(Value::Function(f.clone())), vec![])
                .ok()?;
            return code.emit(Action::Apply, vec![callee, a, b]).ok();
        }
        let value = match (self, expr) {
            (Self::Literal(text), "$_") => integer_literal(text)?,
            (Self::Literal(text), "length($_)") => {
                let quote = text.chars().next()?;
                let body = text.strip_prefix(quote)?.strip_suffix(quote)?;
                if !matches!(quote, '\'' | '"')
                    || !body.is_ascii()
                    || body.contains([quote, '\\', '$', '@'])
                {
                    return None;
                }
                isize::try_from(body.len()).ok()?
            }
            (Self::Count(n), "scalar @$_") => isize::try_from(*n).ok()?,
            (Self::Fields(fields), s) if s.starts_with("$_->{") => {
                *fields.get(s.strip_prefix("$_->{")?.strip_suffix('}')?)?
            }
            _ => integer_literal(expr)?,
        };
        literal(code, value)
    }

    fn decide(&self, predicate: &str) -> Option<bool> {
        let mut code = StaticProgram::default();
        let mut result = None;
        for clause in predicate.split("&&") {
            let (left, op, right) = order::comparison(clause)?;
            let a = self.operand(left, &mut code)?;
            let b = self.operand(right, &mut code)?;
            let cmp = Primitive::comparison(op)?;
            let test = code.emit(Action::Primitive(cmp), vec![a, b]).ok()?;
            result = Some(match result {
                Some(prev) => code
                    .emit(Action::Primitive(Primitive::And), vec![prev, test])
                    .ok()?,
                None => test,
            });
        }
        let Value::Bool(value) = code.finish(0, result?).ok()?.run(vec![]).ok()? else {
            return None;
        };
        Some(value)
    }
}

pub(crate) fn decide(predicate: &str, subject: &str) -> Option<bool> {
    Subject::Literal(subject).decide(predicate)
}
impl Check<'_> {
    fn literal_decision(&self, n: Expr<'_>, p: &str) -> Option<bool> {
        if self.out.nonstandard_arithmetic && crate::stdlib::policy::needs_ordinary_arithmetic(p) {
            return None;
        }
        let instruction = self.program.instruction(n.without_hashref_plus());
        let subject = match instruction.op {
            crate::ir::Op::ArrayRef
                if instruction.inputs.iter().all(|v| {
                    matches!(v.kind(), "number" | "scalar" | "undef")
                        || crate::extension::literal(*v).is_some()
                }) =>
            {
                Subject::Count(instruction.inputs.len())
            }
            crate::ir::Op::HashRef if instruction.inputs.len().is_multiple_of(2) => {
                let mut fields = BTreeMap::new();
                for pair in instruction.inputs.as_chunks::<2>().0 {
                    let key = crate::extension::literal(pair[0])?;
                    if !crate::source::identifier(key) {
                        return None;
                    }
                    fields.insert(key, integer_literal(pair[1].text())?);
                }
                Subject::Fields(fields)
            }
            _ => Subject::Literal(n.text()),
        };
        subject.decide(p)
    }
    pub(super) fn refinement(&mut self, n: Expr<'_>, base: &Ty, p: &str, got: &Ty, context: &str) {
        let before = self.out.issues.len();
        self.check_arg(n, base, got, context);
        if self.out.issues.len() != before {
            return;
        }
        if self.known(n, p, got) {
            return;
        }
        match self.literal_decision(n, p) {
            Some(true) => {}
            Some(false) => self.out.emit(
                n.span(),
                "TypeMismatch",
                format!("{context}: {} violates {p}", n.text()),
            ),
            None => self.out.emit(
                n.span(),
                "Unproven",
                format!("{context}: cannot establish {p} for {}", n.text()),
            ),
        }
    }
}

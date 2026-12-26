//! Decide only a side-effect-free fragment on literal subjects. Never
//! interpret arbitrary Perl in the editor or use unknown facts as proof.
use super::*;
fn integer(expr: &str, subject: &str) -> Option<i128> {
    let expr = expr.trim();
    if expr == "$_" {
        return subject.parse().ok();
    }
    if expr == "length($_)" {
        let quote = subject.chars().next()?;
        if !matches!(quote, '\'' | '"') || subject.contains(['\\', '$', '@']) {
            return None;
        }
        return Some(
            subject
                .strip_prefix(quote)?
                .strip_suffix(quote)?
                .chars()
                .count() as i128,
        );
    }
    if let Some(n) = expr
        .strip_prefix("$_")
        .and_then(|v| v.trim().strip_prefix('%'))
    {
        return subject
            .parse::<i128>()
            .ok()?
            .checked_rem(n.trim().parse().ok()?);
    }
    expr.parse().ok()
}
pub(crate) fn decide(predicate: &str, subject: &str) -> Option<bool> {
    for clause in predicate.split("&&") {
        let (l, op, r) = ["<=", ">=", "==", "!=", "<", ">"]
            .into_iter()
            .find_map(|op| clause.split_once(op).map(|(a, b)| (a, op, b)))?;
        let a = integer(l, subject)?;
        let b = integer(r, subject)?;
        let holds = match op {
            "<=" => a <= b,
            ">=" => a >= b,
            "==" => a == b,
            "!=" => a != b,
            "<" => a < b,
            _ => a > b,
        };
        if !holds {
            return Some(false);
        }
    }
    Some(true)
}
impl Check<'_> {
    fn literal_decision(&self, mut n: Expr<'_>, p: &str) -> Option<bool> {
        if let Some(result) = decide(p, n.text()) {
            return Some(result);
        }
        if n.text().starts_with('+') {
            n = n.first()?;
        }
        let instruction = self.program.instruction(n);
        let mut test = p.to_owned();
        match instruction.op {
            crate::ir::Op::ArrayRef
                if instruction.inputs.iter().all(|v| {
                    matches!(v.kind(), "number" | "scalar" | "undef")
                        || crate::extension::literal(*v).is_some()
                }) =>
            {
                test = test.replace("scalar @$_", &instruction.inputs.len().to_string());
            }
            crate::ir::Op::HashRef if instruction.inputs.len().is_multiple_of(2) => {
                let mut fields = BTreeMap::new();
                for pair in instruction.inputs.as_chunks::<2>().0 {
                    let key = crate::extension::literal(pair[0])?;
                    if !crate::source::identifier(key) || pair[1].text().parse::<i128>().is_err() {
                        return None;
                    }
                    fields.insert(key, pair[1].text());
                }
                for (key, v) in fields {
                    test = test.replace(&format!("$_->{{{key}}}"), v)
                }
            }
            _ => return None,
        }
        decide(&test, "")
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

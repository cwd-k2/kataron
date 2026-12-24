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
    pub(super) fn refinement(&mut self, n: Expr<'_>, base: &Ty, p: &str, got: &Ty, context: &str) {
        self.check_arg(n, base, got, context);
        if base.accepts(got) == Verdict::Error {
            return;
        }
        if self.known(n, p, got) {
            return;
        }
        match decide(p, n.text()) {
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

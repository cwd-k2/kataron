//! Lower bounds from comparisons of Perl array lengths. A comparison
//! against another array uses only its nonnegative length.
use super::*;
fn lower_bound(expr: Expr<'_>) -> Option<usize> {
    if expr.kind() == "array" {
        return Some(0);
    }
    if expr.kind() != "number" || expr.text().starts_with('0') && expr.text() != "0" {
        return None;
    }
    expr.text().parse().ok()
}
impl Check<'_> {
    pub(super) fn length_guard(&mut self, test: Expr<'_>, truth: bool) {
        let (Some(a), Some(b)) = (test.field("left"), test.field("right")) else {
            return;
        };
        let (array, min, strict) = match (test.get("operator"), truth) {
            (">", true) | ("<=", false) => (a, b, true),
            (">=", true) | ("<", false) => (a, b, false),
            ("<", true) | (">=", false) => (b, a, true),
            ("<=", true) | (">", false) => (b, a, false),
            ("==", true) | ("!=", false) if a.kind() == "array" => (a, b, false),
            ("==", true) | ("!=", false) => (b, a, false),
            _ => return,
        };
        if array.kind() != "array" {
            return;
        }
        if let Some(n) = lower_bound(min).and_then(|n| n.checked_add(strict as usize)) {
            if let Some(slot) = self.env.get_mut(&self.program.binding(array)) {
                slot.require_length(n);
            }
        }
    }
}
impl Slot {
    pub(in crate::check) fn minimum_length(&self) -> usize {
        match self.relation {
            Relation::MinLength(n, _) => n,
            _ => 0,
        }
    }
    pub(in crate::check) fn contains_offset(&self, offset: isize) -> bool {
        let n = self.minimum_length();
        if offset < 0 {
            offset.unsigned_abs() <= n
        } else {
            (offset as usize) < n
        }
    }
    pub(in crate::check) fn require_length(&mut self, n: usize) {
        if n > 0 {
            self.relation = match self.relation {
                Relation::MinLength(old, offset) => Relation::MinLength(old.max(n), offset),
                _ => Relation::MinLength(n, None),
            };
        }
    }
}

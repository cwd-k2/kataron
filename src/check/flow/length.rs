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
    // A canonical counter visits exactly 0..limit-1 if its body
    // completes. Only a single unconditional store proves a dense prefix.
    pub(super) fn counted_range(&self, n: Expr<'_>) -> Option<(Binding, usize)> {
        let init = n.field("initialiser")?.first()?;
        let cond = n.field("condition")?.first()?;
        let step = n.field("iterator")?;
        let var = init.field("left")?;
        let var = var.field("variable").unwrap_or(var);
        if var.kind() != "scalar"
            || init.get("operator") != "="
            || init.get("right") != "0"
            || cond.get("operator") != "<"
            || cond.get("left") != var.text()
            || step.kind() != "postinc_expression"
            || !step.text().ends_with("++")
            || step.get("operand") != var.text()
        {
            return None;
        }
        let limit = lower_bound(cond.field("right")?)?;
        (limit > 0).then(|| (self.program.binding(var), limit))
    }
    pub(super) fn initialized_prefix(&mut self, n: Expr<'_>, counter: &Binding, limit: usize) {
        let Some(body) = n.field("block") else { return };
        let stmts = body.children();
        let [only] = stmts.as_slice() else { return };
        let Some(store) = only
            .first()
            .filter(|x| x.kind() == "assignment_expression" && x.get("operator") == "=")
        else {
            return;
        };
        let Some(dest) = store
            .field("left")
            .filter(|v| v.kind() == "array_element_expression")
        else {
            return;
        };
        if let (Some(base), Some(index), Some(rhs)) =
            (dest.first(), dest.field("index"), store.field("right"))
            && base.kind() == "container_variable"
            && self.program.binding(index) == *counter
            && (rhs.kind() == "number" || crate::extension::literal(rhs).is_some())
            && let Some(slot) = self.env.get_mut(&self.element_binding(dest, base))
        {
            slot.require_length(limit);
        }
    }
    pub(super) fn length_guard(&mut self, test: Expr<'_>, truth: bool) {
        let (Some(a), Some(b)) = (test.field("left"), test.field("right")) else {
            return;
        };
        let (array, min, strict) = match (test.get("operator"), truth) {
            (">", true) | ("<=", false) => (a, b, true),
            (">=", true) | ("<", false) => (a, b, false),
            ("<", true) | (">=", false) => (b, a, true),
            ("<=", true) | (">", false) => (b, a, false),
            ("==", true) | ("!=", false)
                if a.kind() == "array" || a.get("function") == "length" =>
            {
                (a, b, false)
            }
            ("==", true) | ("!=", false) => (b, a, false),
            _ => return,
        };
        // Normalize both orientations of the comparison. A lower bound
        // and a strict upper bound must refer to the same lexical index.
        if array.kind() == "scalar"
            && lower_bound(min).is_some()
            && let Some(slot) = self.env.get_mut(&self.program.binding(array))
            && slot.current == Int
            && slot.relation == Relation::None
        {
            slot.relation = Relation::Nonnegative;
        }
        let array = if array.get("function") == "length" && self.lookup("length").is_none() {
            let Some(v) = array.first().filter(|v| v.kind() == "scalar") else {
                return;
            };
            v
        } else if matches!(array.kind(), "array" | "array_deref_expression") {
            let base = array_base(array);
            if strict
                && min.kind() == "scalar"
                && let Some(id) = self
                    .env
                    .get(&self.program.binding(min))
                    .filter(|s| s.current == Int)
                    .map(|s| s.def.start)
                && let Some(slot) = self.env.get_mut(&self.program.binding(base))
            {
                slot.relation = Relation::LongerThan(id);
            }
            base
        } else {
            return;
        };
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

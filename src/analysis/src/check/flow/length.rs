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
enum Measure {
    Count(Binding),
    Last(Binding),
    Text(Binding),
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
    // An index is one less than its count. Normalize observations to the
    // binding whose storage changes on a resize. Do not evaluate any operand
    // again or attach a lower bound to the result of an arbitrary call.
    fn measure(&self, expr: Expr<'_>) -> Option<Measure> {
        let mut node = crate::ir::ungroup(expr);
        if node.get("function") == "scalar" && self.lookup("scalar").is_none() {
            node = crate::ir::ungroup(node.first()?);
        }
        match node.kind() {
            "array" | "array_deref_expression" => {
                let base = aggregate_base(node);
                matches!(base.kind(), "array" | "scalar")
                    .then(|| Measure::Count(self.program.binding(base)))
            }
            "arraylen" | "arraylen_deref_expression" => {
                self.last_index_binding(node).map(Measure::Last)
            }
            _ if self.standard_input(node) == Some(crate::stdlib::Evaluation::MeasureText) => {
                let value = node.first().filter(|x| x.kind() == "scalar")?;
                Some(Measure::Text(self.program.binding(value)))
            }
            _ => None,
        }
    }

    // A direct count test may use either operand order. Only a literal
    // is exact: the zero lower bound of another array is not its length.
    pub(super) fn argument_test(&self, test: Expr<'_>) -> Option<bool> {
        let test = crate::ir::ungroup(test);
        let inst = self.program.instruction(test);
        if let (Op::Unary("!" | "not"), [inner]) = (inst.op, inst.inputs.as_slice()) {
            return self.argument_test(*inner).map(|t| !t);
        }
        let key = Binding::Named("@_".into());
        let count = |expr| matches!(self.measure(expr), Some(Measure::Count(k)) if k == key);
        let slot = self.env.get(&key)?;
        let (lo, hi) = slot.argument_bounds()?;
        let (op, limit, reverse) = match (inst.op, inst.inputs.as_slice()) {
            (Op::Binary(op), [left, right]) => {
                let (number, reverse) = if count(*left) {
                    (*right, false)
                } else if count(*right) {
                    (*left, true)
                } else {
                    return None;
                };
                let number = crate::ir::ungroup(number);
                if number.kind() != "number" {
                    return None;
                }
                (op, lower_bound(number)?, reverse)
            }
            _ if count(test) => ("!=", 0, false),
            _ => return None,
        };
        if matches!(op, "==" | "!=") {
            if lo != hi && (lo..=hi).contains(&limit) {
                return None;
            }
            return Some((lo == limit) == (op == "=="));
        }
        let compare = |n| {
            let (a, b) = if reverse { (limit, n) } else { (n, limit) };
            Some(match op {
                "<" => a < b,
                "<=" => a <= b,
                ">" => a > b,
                ">=" => a >= b,
                _ => return None,
            })
        };
        let first = compare(lo)?;
        (first == compare(hi)?).then_some(first)
    }

    pub(super) fn length_guard(&mut self, test: Expr<'_>, truth: bool) {
        let (Some(a), Some(b)) = (test.field("left"), test.field("right")) else {
            // The last index of an empty array is -1, which is true in Perl.
            if truth
                && let Some(Measure::Count(key)) = self.measure(test)
                && let Some(slot) = self.env.get_mut(&key)
            {
                slot.require_length(1);
            }
            return;
        };
        let (value, min, strict) = match (test.get("operator"), truth) {
            (">", true) | ("<=", false) => (a, b, true),
            (">=", true) | ("<", false) => (a, b, false),
            ("<", true) | (">=", false) => (b, a, true),
            ("<=", true) | (">", false) => (b, a, false),
            ("==", true) | ("!=", false) if self.measure(a).is_some() => (a, b, false),
            ("==", true) | ("!=", false) => (b, a, false),
            _ => return,
        };
        if value.kind() == "scalar"
            && lower_bound(min).is_some()
            && let Some(slot) = self.env.get_mut(&self.program.binding(value))
            && slot.current == Int
            && slot.relation == Relation::None
        {
            slot.relation = Relation::Nonnegative;
        }
        let Some(measure) = self.measure(value) else {
            return;
        };
        let offset = usize::from(strict) + usize::from(matches!(measure, Measure::Last(_)));
        let indexed = !matches!(measure, Measure::Text(_));
        let (Measure::Count(key) | Measure::Last(key) | Measure::Text(key)) = measure;
        if indexed
            && offset > 0
            && min.kind() == "scalar"
            && let Some(id) = self
                .env
                .get(&self.program.binding(min))
                .filter(|s| s.current == Int)
                .map(|s| s.def.start)
            && let Some(slot) = self.env.get_mut(&key)
        {
            slot.relation = Relation::LongerThan(id);
        }
        if let Some(n) = lower_bound(min).and_then(|n| n.checked_add(offset))
            && let Some(slot) = self.env.get_mut(&key)
        {
            slot.require_length(n);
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

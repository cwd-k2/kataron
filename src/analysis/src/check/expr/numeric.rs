use super::*;

// Use the decimal scale, never a round trip through f64. A fractional
// spelling close to an integer must not become a proof by rounding.
pub(in crate::check) fn literal(text: &str) -> Ty {
    if text.starts_with("0x") || text.starts_with("0X") {
        return if text.contains(['.', 'p', 'P']) {
            Num
        } else {
            Int
        };
    }
    if !text.contains(['.', 'e', 'E']) {
        return Int;
    }
    let raw = text.replace('_', "");
    let (mantissa, exp) = match raw.split_once(['e', 'E']) {
        Some((m, e)) => match e.parse::<i32>() {
            Ok(x) => (m, x),
            Err(_) => return Num,
        },
        None => (raw.as_str(), 0),
    };
    let fraction = mantissa.split_once('.').map_or(0, |(_, f)| f.len());
    let digits = mantissa.replace('.', "");
    let significant = digits.trim_start_matches('0');
    if significant.is_empty() {
        return Int;
    }
    let scale = i64::from(exp) - fraction as i64;
    let trailing = significant.len() - significant.trim_end_matches('0').len();
    // Stay inside the exact decimal integer range of a standard Perl NV.
    if scale + trailing as i64 >= 0 && significant.len() as i64 + scale <= 15 {
        Int
    } else {
        Num
    }
}

use crate::source::numeric_literal;

impl Check<'_> {
    // Only a fixed prefix has a known correspondence to the target slots.
    pub(in crate::check) fn numeric_slots(&self, items: &[Expr<'_>]) -> Vec<bool> {
        let mut result = vec![];
        for &item in items {
            match item.kind() {
                "quoted_word_list" => {
                    result.extend(item.get("content").split_whitespace().map(numeric_literal))
                }
                "scalar" | "string_literal" | "number" => result.push(self.numeric_text(item)),
                _ => break,
            }
        }
        result
    }

    pub(in crate::check) fn numeric_text(&self, n: Expr<'_>) -> bool {
        if self.call_numeric(n) == NumericUse::Always
            || n.text()
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .and_then(crate::stdlib::environment::name)
                .is_some_and(|a| a.constant && matches!(a.read, Num | Int))
        {
            return true;
        }
        if n.kind() == "scalar" {
            return self.env.get(&self.program.binding(n)).is_some_and(|slot| {
                slot.numeric || matches!(slot.relation, Relation::HashKey | Relation::KeyOf(_))
            });
        }
        if n.kind() == "conditional_expression"
            && ["consequent", "alternative"].iter().all(|field| {
                n.field(field).is_some_and(|v| {
                    self.numeric_text(v)
                        || (v.get("operator") == "-"
                            && v.get("left") == "0"
                            && v.field("right").is_some_and(|x| self.numeric_text(x)))
                })
            })
        {
            return true;
        }
        if n.kind() == "array_element_expression" {
            return n
                .first()
                .and_then(|base| self.env.get(&self.element_binding(n, base)))
                .is_some_and(|s| s.numeric);
        }
        if n.kind() == "conditional_expression"
            && n.field("consequent")
                .is_some_and(|e| self.ambient_map(e).is_some_and(|a| a.numeric_counter))
            && n.field("alternative").is_some_and(|e| e.kind() == "number")
        {
            return true;
        }
        if matches!(
            self.standard_input(n),
            Some(crate::stdlib::Evaluation::Remove(_))
        ) {
            return n
                .first()
                .and_then(|v| self.env.get(&self.program.binding(v)))
                .is_some_and(|s| s.numeric);
        }
        if let Some((parts, delim, input)) = self.partition(n) {
            let pattern = delim.get("content");
            let escaped = pattern.strip_prefix('\\').filter(|s| s.len() == 1);
            return parts
                .numeric_parts
                .iter()
                .any(|&s| escaped == Some(s) || (s.starts_with('[') && s == pattern))
                && self.numeric_text(input);
        }
        if let Some((i, formats)) = self
            .standard_plan(n)
            .and_then(|p| p.numeric_literal.as_ref())
        {
            return n
                .field("arguments")
                .and_then(|a| a.list().get(*i).copied())
                .and_then(crate::extension::literal)
                .is_some_and(|fmt| formats.contains(&fmt));
        }
        crate::extension::literal(n).is_some_and(numeric_literal)
    }
    pub(super) fn binary(&mut self, n: Expr<'_>, op: &str, a: Ty, b: Ty) -> Ty {
        use crate::stdlib::policy::{Domain::*, domain};
        let constraint = domain(op);
        if constraint == TextEquality
            && let Some(left) = n.field("left").filter(|_| {
                n.field("right")
                    .and_then(crate::extension::literal)
                    .is_some()
            })
            && let Some(pos) = self
                .env
                .get(&self.program.binding(left))
                .and_then(|s| self.body.params.positions.get(&s.def.start))
        {
            self.body.params.text_cases.insert(*pos);
        }
        if matches!(constraint, Numeric | Coercion | Identity | Order) {
            let equality = constraint == Identity;
            if let (Some(left), Some(right)) = (n.field("left"), n.field("right")) {
                // Numeric equality also compares reference identities. A
                // pair of unknowns supplies no evidence for a Num parameter.

                if a == Unknown
                    && !self.numeric_text(left)
                    && (!equality || matches!(b, Int | Num | Bool))
                {
                    self.constrain(left, &Num)
                }
                if b == Unknown
                    && !(constraint == Coercion && left.text() == "0")
                    && !self.numeric_text(right)
                    && (!equality || matches!(a, Int | Num | Bool))
                {
                    self.constrain(right, &Num)
                }
            }
            let code_identity = equality
                && (["left", "right"]
                    .iter()
                    .any(|f| n.get(f).starts_with(r"\&"))
                    || matches!((a.defined(), b.defined()), (Fn(_), Fn(_))));
            let identity = equality
                && ["left", "right"].iter().all(|field| {
                    n.field(field).is_some_and(|site| {
                        self.external(site.get("function"))
                            .is_some_and(|s| s.guard == external::Guard::Identity)
                            && site.field("arguments").is_some_and(|a| a.list().len() == 1)
                    })
                });
            let comparison = matches!(constraint, Identity | Order);
            for (t, field) in [(&a, "left"), (&b, "right")] {
                // Blessed values admit address comparisons and may overload
                // ordering. Neither operation makes them numeric operands.
                if matches!(t, Object(_)) && comparison
                    || *t == Unknown
                    || *t == Bool
                    || matches!(t,Union(arms) if arms.iter().all(|arm| matches!(arm, Int | Num | Bool)))
                    || equality
                        && matches!(t,Union(ts) if ts.iter().all(|v|matches!(v,Fn(_)|Object(_)|Int|Num|Bool|Array(_)|TupleRef(_)|ScalarRef(_)|Record(_)|Open(..)|Hash(_))))
                    || matches!(
                        t,
                        Fn(_)
                            | Array(_)
                            | TupleRef(_)
                            | ScalarRef(_)
                            | Record(_)
                            | Open(..)
                            | Hash(_)
                    ) && equality
                {
                    continue;
                }
                if let Some(site) = n.field(field) {
                    // Perl compares VERSION results numerically in version
                    // guards. Do not grant arithmetic or an override this
                    // contextual coercion.
                    if comparison
                        && self
                            .body
                            .tests
                            .comparison_calls
                            .contains(&(site.span().start, site.span().end))
                        || code_identity && matches!(t.defined(), Fn(_))
                        || identity && *t != Undef
                        || self.numeric_text(site)
                        || site.kind() == "postinc_expression" && *t == Undef
                        || site.kind() == "hash_element_expression"
                            && self.ambient_map(site).is_some_and(|a| a.numeric_counter)
                            && self.body.tests.counters.contains(site.text())
                        || constraint == Coercion
                            && n.get("left") == "0"
                            && field == "right"
                            && crate::extension::literal(site).is_none()
                            && (*t == Str
                                || matches!(t, Union(arms) if arms.iter().all(|a| matches!(a, Int | Num | Str | Undef))))
                    {
                        continue;
                    }
                }
                self.expect(n, &Num, t, "numeric operand");
            }
        }
        rules::binary(op, a, b, &self.given)
    }
}

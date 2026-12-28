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
        if self.standard_input(n).is_some_and(|eval| eval.consumes()) {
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
        self.binary_at(n, op, a, b, [n.field("left"), n.field("right")])
    }

    pub(in crate::check) fn binary_at(
        &mut self,
        n: Expr<'_>,
        op: &str,
        a: Ty,
        b: Ty,
        sites: [Option<Expr<'_>>; 2],
    ) -> Ty {
        use crate::stdlib::policy::{Evidence, operator};
        let Some(rule) = operator(op) else {
            return Unknown;
        };
        if rule.literal_case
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
        if let Some(requirement) = &rule.constraint {
            let types = [&a, &b];
            // All facts come from the same evaluated operands. Inferred
            // requirements on one side cannot change the other's evidence.
            let decisions = [0, 1].map(|i| {
                requirement.decide(types, i, |key| {
                    let site = sites[i];
                    match key {
                        Evidence::NumericText => site.is_some_and(|s| self.numeric_text(s)),
                        Evidence::Literal => site.and_then(crate::extension::literal).is_some(),
                        Evidence::PostIncrement => {
                            site.is_some_and(|s| s.kind() == "postinc_expression")
                        }
                        Evidence::Counter => site.is_some_and(|s| {
                            s.kind() == "hash_element_expression"
                                && self.ambient_map(s).is_some_and(|a| a.numeric_counter)
                                && self.body.tests.counters.contains(s.text())
                        }),
                        Evidence::Comparison => site.is_some_and(|s| {
                            self.body
                                .tests
                                .comparison_calls
                                .contains(&(s.span().start, s.span().end))
                        }),
                        Evidence::LeftZero => n.get("left") == "0",
                        Evidence::CodeLiteral => {
                            sites.iter().flatten().any(|s| s.text().starts_with(r"\&"))
                        }
                        Evidence::PairedIdentity => {
                            let [left, right] = sites.map(|site| {
                                let spec = *self.body.tests.prototypes.get(&site?.id())?;
                                spec.paired.contains(&op).then_some(spec)
                            });
                            left.zip(right).is_some_and(|(a, b)| std::ptr::eq(a, b))
                        }
                    }
                })
            });
            for (i, decision) in decisions.into_iter().enumerate() {
                match decision {
                    Err(reason) => self.out.emit(n.span(), "InvalidRule", reason),
                    Ok(infer) if *types[i] == Unknown => {
                        if infer
                            && let [Some(_), Some(_)] = sites
                            && let Some(site) = sites[i]
                        {
                            self.constrain(site, &requirement.expected);
                        }
                    }
                    Ok(false) => self.expect(n, &requirement.expected, types[i], requirement.label),
                    Ok(true) => (),
                }
            }
        }
        rule.result(&[a, b], &self.given)
    }
}

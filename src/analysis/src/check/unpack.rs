//! List assignment consumes an already evaluated sequence. Keep padding,
//! tail consumption and lexical storage contracts separate.
use super::*;

struct Values {
    slots: std::vec::IntoIter<Ty>,
    extra: Option<Ty>,
    minimum: usize,
}

impl Values {
    // A scalar pads an exhausted tail with undef. A slurpy variable
    // collects only values actually supplied.
    fn take(&mut self, i: usize, kind: &str) -> Ty {
        if kind == "hash" {
            // A hash consumes every remaining key/value pair. An implicit
            // argument tuple describes only the known positional prefix.
            self.slots = Vec::new().into_iter();
            self.extra = None;
            Hash(Box::new(Unknown))
        } else if kind == "array" {
            match self.extra.take() {
                Some(t) => self.slots.by_ref().fold(t, Ty::join).array(),
                None => Tuple(self.slots.by_ref().collect()),
            }
        } else {
            match self.slots.next() {
                Some(value) if i < self.minimum => value,
                Some(value) => value.nullable(),
                None => self.extra.clone().map(Ty::nullable).unwrap_or(Undef),
            }
        }
    }
}

fn scientific_split(n: Expr<'_>) -> bool {
    if n.get("function") != "split" {
        return false;
    }
    let Some(args) = n.field("arguments") else {
        return false;
    };
    matches!(args.list().as_slice(), [sep, input, ..]
        if matches!(sep.get("content"), "e" | "E" | "[eE]" | "[Ee]")
            && crate::extension::literal(*input).is_none())
}

impl Check<'_> {
    fn destructured_values(&self, r: Option<Expr<'_>>, result: &Ty) -> Values {
        let row = r.and_then(|src| self.argument_row(src));
        let minimum = row.as_ref().map_or(usize::MAX, |a| a.minimum);
        let (fixed, extra) = match (row, result) {
            (Some(a), _) => (a.prefix.to_vec(), Some(a.rest.clone())),
            (None, Tuple(xs)) => {
                let open = self.body.params.open && r.is_some_and(crate::ir::is_arguments);
                let uncertain = xs == &[Unknown]
                    && r.is_some_and(|src| {
                        src.list().iter().any(|n| {
                            n.kind().ends_with("_call_expression")
                                || n.kind() == "conditional_expression"
                        })
                    });
                (xs.clone(), (open || uncertain).then_some(Unknown))
            }
            (None, Array(t)) => (vec![], Some(t.as_ref().clone())),
            (None, Unknown) => (vec![], Some(Unknown)),
            _ => (vec![], None),
        };

        Values {
            slots: fixed.into_iter(),
            extra,
            minimum,
        }
    }

    pub(super) fn unpack(&mut self, l: Expr<'_>, r: Option<Expr<'_>>) -> Ty {
        let result = r.map_or_else(|| Tuple(vec![]), |n| self.sequence(n.list()));
        let group = self.annotation(l);
        if let (Some(expected), Some(src)) = (&group, r) {
            self.check_arg(src, expected, &result, "destructuring")
        }
        // The tuple annotation also bounds later writes to individual slots.
        let mut bounds = match group {
            Some(Tuple(ts)) => ts.into_iter(),
            _ => Vec::new().into_iter(),
        };
        let mut cursor = self.destructured_values(r, &result);
        let declaration = l.kind() == "variable_declaration";
        let vars = if declaration {
            l.children()
        } else if l.kind() == "stub_expression" {
            vec![]
        } else {
            l.list()
        };
        let groups = r.and_then(captures::groups).unwrap_or_default();
        let copied = r.map_or_else(Vec::new, Expr::list);
        let mut numeric = self.numeric_slots(&copied);
        let decimal_parts = r.is_some_and(scientific_split);
        for (i, site) in vars.into_iter().enumerate() {
            let var = site.field("variable").unwrap_or(site);
            if matches!(var.kind(), "array" | "hash") {
                numeric.truncate(i);
            }
            let value = cursor.take(i, var.kind());
            let bound = if var.kind() == "array" && bounds.len() != 0 {
                Some(Tuple(bounds.by_ref().collect()))
            } else {
                bounds.next()
            };
            if var.kind() == "undef_expression" {
                continue;
            }
            let observed_numeric =
                groups.get(i).is_some_and(|g| g.numeric) || numeric.get(i) == Some(&true);
            if !declaration && site.kind() != "variable_declaration" {
                let binding = self.program.binding(var);
                let bound = self.binding_bound(&binding).cloned();
                if let Some(t) = &bound {
                    self.check_arg(var, t, &value, "list assignment");
                }
                let was_numeric = self.env.get(&binding).is_some_and(|s| s.numeric);
                let next_numeric = observed_numeric
                    || was_numeric
                        && (matches!(value, Num | Int)
                            || copied.get(i).copied().and_then(crate::extension::literal)
                                == Some(""));
                self.rebind(&binding, Some(var.text()), value);
                if let Some(slot) = self.env.get_mut(&binding) {
                    slot.numeric = next_numeric;
                }
                continue;
            }
            let expected = self.annotation(var);
            if let Some(t) = &expected {
                self.check_arg(var, t, &value, "list slot")
            }
            let expected = expected.or(bound);
            let current = if value.uncertain() {
                value
            } else {
                expected.clone().unwrap_or(value)
            };
            self.define(var, expected, current);
            if var.kind() == "scalar"
                && let [cond] = copied.as_slice()
                && cond.kind() == "conditional_expression"
            {
                let at = |arm: &str| {
                    let list = cond.field(arm)?.list();
                    if !list
                        .iter()
                        .take(i + 1)
                        .all(|x| matches!(x.kind(), "scalar" | "number" | "string_literal"))
                    {
                        return None;
                    }
                    self.receiver(*list.get(i)?, &Unknown)
                };
                if let Some(class) = at("consequent")
                    && Some(&class) == at("alternative").as_ref()
                    && let Some(slot) = self.env.get_mut(&self.program.binding(var))
                {
                    slot.shape = Some(std::sync::Arc::new(relations::Shape::Instance(
                        index::Instance::Fixed(class),
                    )));
                }
            }
            if var.kind() == "hash"
                && self.body.params.open
                && r.is_some_and(|src| {
                    matches!(
                        src.text().split_whitespace().collect::<String>().as_str(),
                        "@_" | "(shift,@_)"
                    )
                })
            {
                self.body.params.named.insert(var.span().start);
            }
            // Only paired components produced by a scientific-notation
            // split can use the subsequent sign/decimal normalization.
            if decimal_parts && i < 2 && var.kind() == "scalar" && self.bound(var).is_none() {
                self.env
                    .get_mut(&self.program.binding(var))
                    .unwrap()
                    .relation = Relation::DecimalPart;
            }
            if observed_numeric && var.kind() == "scalar" {
                self.env
                    .get_mut(&self.program.binding(var))
                    .unwrap()
                    .numeric = true;
            }
        }
        result
    }
}

//! Copy the identity of a reference, never the identity of the scalar
//! containing it. Parallel assignment reads every source before rebinding.
use super::*;
use crate::ir::ungroup;

impl<'a> State<'a> {
    fn copied(&self, rhs: Expr<'a>) -> Identity<'a> {
        let value = ungroup(rhs);
        match value.kind() {
            "scalar" => match self.identity(value.text()) {
                Identity::Field => Identity::Other,
                other => other,
            },
            "refgen_expression" => value
                .first()
                .and_then(|v| self.slot(v))
                .map_or(Identity::Maybe, Identity::SlotRef),
            "number" | "string_literal" | "undef_expression" | "boolean" | "boolean_literal" => {
                Identity::Other
            }
            // Computed results can carry an alias, but cannot prove one.
            _ => Identity::Maybe,
        }
    }
    fn store(&mut self, target: Expr<'a>, value: Identity<'a>) {
        if let Some(key) = self.slot(target) {
            self.fields.insert(key);
        } else if let Some(pair) = self.current(target.text()) {
            *pair = value;
        } else if target.kind() != "scalar" || target.text().starts_with("$$") {
            self.invalidate(target);
        }
    }
}

impl<'a> Flow<'a> {
    pub(super) fn assign(
        &mut self,
        lhs: Expr<'a>,
        rhs: Expr<'a>,
        mut s: State<'a>,
    ) -> Option<State<'a>> {
        let declaration = lhs.kind() == "variable_declaration";
        let list = if declaration {
            lhs.field("variable").is_none()
        } else {
            matches!(lhs.kind(), "list_expression" | "parenthesized_expression")
        };
        if !list {
            s = self.step(rhs, s)?;
            let value = s.copied(rhs);
            if declaration {
                self.declare(lhs, value, &mut s);
            } else {
                s.store(lhs, value);
            }
            return Some(s);
        }
        let targets = if declaration {
            lhs.children()
        } else {
            lhs.list()
        };
        // A later RHS can rebind an earlier scalar still on Perl's
        // argument stack. Evaluate all side effects before reading slots.
        let inputs = rhs.list();
        for &input in &inputs {
            s = self.step(input, s)?;
        }
        let values: Vec<_> = inputs
            .iter()
            .copied()
            .map(ungroup)
            .take_while(|input| {
                matches!(
                    input.kind(),
                    "scalar"
                        | "refgen_expression"
                        | "number"
                        | "string_literal"
                        | "interpolated_string_literal"
                        | "undef_expression"
                        | "boolean"
                        | "boolean_literal"
                )
            })
            .map(|input| s.copied(input))
            .collect();
        let mut exact = values.len() == inputs.len();
        let mut values = values.as_slice();
        for target in targets {
            let value = if let Some((first, rest)) = values.split_first() {
                values = rest;
                *first
            } else if exact {
                Identity::Other
            } else {
                Identity::Maybe
            };
            match target.kind() {
                "undef_expression" => (),
                "scalar" if declaration => self.bind_local(target, value, &mut s),
                "scalar" => s.store(target, value),
                // A slurpy target consumes the rest. Unknown lvalues
                // may affect tracked slots but cannot establish presence.
                _ => {
                    s.invalidate(target);
                    exact = false;
                    values = &[];
                }
            }
        }
        Some(s)
    }
    fn bind_local(&self, var: Expr<'a>, value: Identity<'a>, state: &mut State<'a>) {
        let id = if self.receiver_site == Some(var.id()) {
            Identity::Receiver
        } else {
            value
        };
        state.bind(var.text(), id);
    }
    pub(super) fn declare(&self, lhs: Expr<'a>, value: Identity<'a>, state: &mut State<'a>) {
        for var in lhs.children().into_iter().filter(|v| v.kind() == "scalar") {
            self.bind_local(var, value, state);
        }
    }
}

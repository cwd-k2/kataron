//! Perl splice evaluates the target in array context and its replacement
//! in list context. The removed segment and the remaining storage differ.
use super::*;

fn integer(n: Expr<'_>) -> Option<isize> {
    aggregate::decimal_offset(n.text())
}

fn range(len: usize, args: &[Expr<'_>]) -> Option<crate::Span> {
    let start = match args.get(1).copied().map(integer) {
        None => 0,
        Some(Some(i)) if i < 0 => len.checked_sub(i.unsigned_abs())?,
        Some(Some(i)) => len.min(i as usize),
        _ => return None,
    };
    let end = match args.get(2).copied().map(integer) {
        None => len,
        Some(Some(n)) if n < 0 => len.saturating_sub(n.unsigned_abs()).max(start),
        Some(Some(n)) => start.saturating_add(n as usize).min(len),
        _ => return None,
    };
    Some(start..end)
}

impl Check<'_> {
    pub(super) fn splice(&mut self, site: Expr<'_>, args: &[Expr<'_>]) -> Ty {
        let source = args[0];
        let base = if source.text().starts_with("@$") {
            source.first().and_then(Expr::first).unwrap_or(source)
        } else {
            source
        };
        let key = self.program.binding(base);
        let current = self.array_type(source);
        for &arg in args.iter().take(3).skip(1) {
            let actual = self.scalar(arg);
            if actual == Never {
                return Never;
            }
            if !self.numeric_text(arg) {
                self.expect(arg, &Num, &actual, "splice offset or length");
            }
        }
        let replacement = args.get(3..).unwrap_or_default();
        let added = self.sequence(replacement.to_vec());
        if added == Never {
            return Never;
        }
        let bound = self.binding_bound(&key).cloned();
        if matches!(bound, Some(Tuple(_) | TupleRef(_))) {
            self.out
                .emit(site.span(), "TypeMismatch", "cannot resize a fixed tuple");
            return Unknown;
        }
        let insert = match &added {
            Tuple(ts) => ts.iter().cloned().fold(Never, Ty::join),
            Array(t) => *t.clone(),
            t => t.clone(),
        };
        if let Some(Array(t)) = &bound {
            self.check_arg(site, t, &insert, "splice replacement");
        }
        let (retained, removed) = match current {
            Tuple(_) if source.text() == "@_" && self.body.open_arguments => {
                (Unknown.array(), Unknown.array())
            }
            Tuple(mut items) => {
                if let (Some(span), Tuple(new)) = (range(items.len(), args), added) {
                    let old = items.splice(span, new).collect();
                    (Tuple(items), Tuple(old))
                } else {
                    let elem = items.into_iter().fold(Never, Ty::join);
                    (elem.clone().join(insert).array(), elem.array())
                }
            }
            Array(t) => (
                bound.unwrap_or_else(|| t.as_ref().clone().join(insert).array()),
                Array(t),
            ),
            _ => {
                self.escaped(base, false);
                self.out
                    .emit(site.span(), "Unchecked", "cannot establish splice target");
                return Unknown;
            }
        };
        self.forget(&key);
        if let Some(slot) = self.env.get(&key) {
            let origins = slot.origins.clone();
            self.body.writes.extend(&origins);
            for (binding, slot) in &mut self.env {
                if !slot.origins.is_disjoint(&origins) {
                    slot.relation = Relation::None;
                    slot.shape = None;
                    slot.numeric = false;
                    slot.current = if binding == &key {
                        retained.clone()
                    } else {
                        match &retained {
                            Tuple(ts) => ts.iter().cloned().fold(Never, Ty::join).array(),
                            other => other.clone(),
                        }
                    }
                }
            }
        }
        let last = match &removed {
            Tuple(ts) => ts.last().cloned().unwrap_or(Undef),
            Array(t) => t.as_ref().clone().nullable(),
            _ => unreachable!(),
        };
        if removed.uncertain() {
            self.out
                .emit(site.span(), "Unchecked", "splice has unknown element types");
        }
        builtins::contexts(last, removed)
    }
}

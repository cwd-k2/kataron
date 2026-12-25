//! Evaluate each argument exactly once. None means evaluation terminated.
use super::*;
impl Check<'_> {
    pub(super) fn arguments<'s>(
        &mut self,
        name: &str,
        nodes: &[Expr<'s>],
        resolved: Option<&(usize, crate::types::Sig)>,
        args: &mut Vec<(Expr<'s>, Ty)>,
    ) -> Option<bool> {
        let mut spread = false;
        for &x in nodes {
            if (lists::spread_node(x) || x.kind() == "hash") && name != "scalar" {
                if let Tuple(ts) = self.list_value(x) {
                    args.extend(ts.into_iter().map(|t| (x, t)));
                    continue;
                }
                spread = true;
                continue;
            }
            let expected = resolved
                .as_ref()
                .and_then(|(_, sig)| sig.args.get(args.len()));
            let actual = if x.kind() == "anonymous_array_expression"
                && matches!(expected, Some(TupleRef(_)))
            {
                self.capture(x, true)
            } else if x.kind() == "anonymous_subroutine_expression" {
                // A callback sees the bindings learned from earlier arguments.
                // Its return can bind a further type variable in the final pass.
                let mut params = vec![];
                if let Some((_, sig)) = resolved {
                    if let Some(Fn(cb)) = sig.args.get(args.len()) {
                        params = cb.args.clone();
                        if !sig.vars.is_empty() {
                            let mut known = Bindings::new();
                            for ((_, got), want) in args.iter().zip(&sig.args) {
                                want.bind(got, &mut known);
                            }
                            params = params.iter().map(|t| t.subst(&known)).collect();
                        }
                    }
                }
                self.closure(x, &params)
            } else {
                self.expr(x)
            };
            let actual = if matches!(
                actual,
                Record(_) | Open(..) | ScalarRef(_) | Array(_) | Hash(_) | TupleRef(_)
            ) && !actual.uncertain()
            {
                // A guard narrows a read. Passing a mutable reference uses
                // its invariant storage type, even while the guard holds.
                self.bound(x)
                    .filter(|t| {
                        matches!(
                            t,
                            Record(_) | Open(..) | ScalarRef(_) | Array(_) | Hash(_) | TupleRef(_)
                        )
                    })
                    .cloned()
                    .unwrap_or(actual)
            } else {
                actual
            };
            if actual == Void {
                self.out.emit(
                    x.span(),
                    "VoidUse",
                    "cannot use a Void result as an argument",
                )
            }
            if actual == Never {
                return None;
            }
            let actual = if let Context(_, list) = actual {
                *list
            } else {
                actual
            };
            if let Tuple(ts) = actual {
                args.extend(ts.into_iter().map(|t| (x, t)));
            } else {
                args.push((x, actual));
            }
        }
        Some(spread)
    }
}

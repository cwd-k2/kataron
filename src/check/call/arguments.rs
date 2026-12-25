//! Evaluate each argument exactly once. None means evaluation terminated.
use super::*;
impl Check<'_> {
    pub(super) fn arguments<'s>(
        &mut self,
        name: &str,
        nodes: &[Expr<'s>],
        resolved: Option<&Signature>,
        args: &mut Vec<(Expr<'s>, Ty)>,
    ) -> Option<bool> {
        let mut spread = false;
        let mut deferred = vec![];
        for &x in nodes {
            if (lists::spread_node(x) || x.kind() == "hash") && name != "scalar" {
                if let Tuple(ts) = self.list_value(x) {
                    args.extend(ts.into_iter().map(|t| (x, t)));
                    continue;
                }
                // An expansion after the entire checked prefix of an
                // open Perl signature has no arity or positional obligation.
                if !resolved.is_some_and(|target| {
                    target.variadic
                        && args.len() >= target.minimum.max(target.sig.args.len())
                        && target.sig.requires.is_empty()
                }) {
                    spread = true;
                }
                continue;
            }
            let expected = resolved.and_then(|target| target.sig.args.get(args.len()));
            let actual = if x.kind() == "anonymous_array_expression"
                && matches!(expected, Some(TupleRef(_)))
            {
                self.capture(x, true)
            } else if x.kind() == "anonymous_subroutine_expression" {
                // Creating a closure does not execute its body. Delay contextual
                // typing until value arguments on both sides have been evaluated.
                if let Some(Fn(cb)) = expected {
                    deferred.push((args.len(), x, cb));
                    args.push((x, Unknown));
                    continue;
                }
                self.closure(x, &[])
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
        if let Some(Signature { sig, .. }) = resolved {
            for (index, site, cb) in deferred {
                let mut known = Bindings::new();
                if !spread {
                    for ((_, got), want) in args.iter().zip(&sig.args) {
                        if *got != Unknown {
                            want.bind(got, &mut known);
                        }
                    }
                }
                let params = if sig.vars.is_empty() {
                    cb.args.clone()
                } else {
                    cb.args.iter().map(|t| t.subst(&known)).collect()
                };
                args[index].1 = self.closure(site, &params);
            }
        }
        Some(spread)
    }
}

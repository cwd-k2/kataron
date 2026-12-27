//! Evaluate each argument exactly once. None means evaluation terminated.
use super::*;
#[derive(Clone, Copy)]
pub(super) enum Positions {
    Exact,
    // Values between the first and last unknown expansion have no
    // stable position even when the callee fixes the total length.
    Spread { prefix: usize, suffix_start: usize },
}

impl Check<'_> {
    pub(super) fn arguments<'s>(
        &mut self,
        name: &str,
        nodes: &[Expr<'s>],
        resolved: Option<&Signature>,
        scalar_first: bool,
        args: &mut Vec<(Expr<'s>, Ty)>,
    ) -> Option<Positions> {
        let mut positions = Positions::Exact;
        let mut deferred = vec![];
        for &x in nodes {
            if scalar_first && args.is_empty() {
                let value = self.scalar(x);
                if value == Never {
                    return None;
                }
                args.push((x, value));
                continue;
            }
            // Parentheses inside an argument list do not impose scalar
            // context. Expand the group once before checking later slots.
            let group = x.kind() == "parenthesized_expression" && x.list().len() != 1;
            if (group
                || lists::spread_node(x)
                || matches!(x.kind(), "hash" | "conditional_expression"))
                && name != "scalar"
            {
                if let Some(row) = self.argument_row(x) {
                    args.extend(
                        row.prefix
                            .iter()
                            .take(row.minimum)
                            .cloned()
                            .map(|ty| (x, ty)),
                    );
                    let remaining = row.elements_from(row.minimum);
                    if remaining != Never {
                        positions.expand(args, x, remaining.array(), resolved);
                    }
                    continue;
                }
                let list = self.list_value(x);
                positions.expand(args, x, list, resolved);
                continue;
            }
            let expected = if matches!(positions, Positions::Exact) {
                resolved
                    .and_then(|target| target.parameter(args.len()))
                    .and_then(|ty| Self::literal_context(x, ty))
            } else {
                None
            };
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
            if matches!(actual, Context(..) | Tuple(_)) {
                match lists::list_projection(actual) {
                    list @ (Tuple(_) | Array(_) | Unknown) => {
                        positions.expand(args, x, list, resolved)
                    }
                    single => args.push((x, single)),
                }
            } else {
                args.push((x, actual));
            }
        }
        if let Some(Signature { sig, .. }) = resolved {
            for (index, site, cb) in deferred {
                let mut known = Bindings::new();
                if matches!(positions, Positions::Exact) {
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
                let result = cb.ret.subst(&known);
                args[index].1 = self.closure_in_context(site, &params, Some(&result));
            }
        }
        Some(positions)
    }
}

// An earlier list producer can shift the guarded slot even when its
// scalar type looks precise. A later expression can write an aliased slot
// before Perl copies @_. Only use an unambiguous, stable argument.
pub(super) fn stable_argument<'a, 's>(
    call: Call<'_, '_>,
    args: &'a [(Expr<'s>, Ty)],
    index: usize,
) -> Option<&'a (Expr<'s>, Ty)> {
    let actual = args.get(index)?;
    let offset = usize::from(call.kind == Kind::Method);
    let literal = |arg: Expr<'_>| {
        matches!(
            arg.kind(),
            "number" | "undef_expression" | "boolean" | "boolean_literal"
        ) || crate::extension::literal(arg).is_some()
    };
    if args.len() != call.nodes.len() + offset
        || !call.nodes.iter().enumerate().all(|(i, arg)| {
            literal(*arg)
                || i + offset <= index
                    && (matches!(
                        arg.kind(),
                        "scalar"
                            | "anonymous_array_expression"
                            | "anonymous_hash_expression"
                            | "string_literal"
                            | "interpolated_string_literal"
                    ) || (arg.kind() == "unary_expression"
                        && arg.get("operator") == "+"
                        && arg
                            .first()
                            .is_some_and(|v| v.kind() == "anonymous_hash_expression")))
        })
    {
        return None;
    }
    Some(actual)
}

impl Signature {
    fn parameter(&self, index: usize) -> Option<&Ty> {
        self.sig.args.get(index).or_else(|| {
            if self.tail == Tail::Repeated {
                self.sig.args.last()
            } else {
                None
            }
        })
    }
}

impl Positions {
    pub(super) fn prefix(self, count: usize) -> usize {
        match self {
            Self::Exact => count,
            Self::Spread { prefix, .. } => prefix,
        }
    }

    // Each unknown expansion may insert any number of values before
    // a later argument. Invalidate every possible alias of a write.
    pub(super) fn writes(self, count: usize, mut slots: BTreeSet<usize>) -> BTreeSet<usize> {
        if let Self::Spread { prefix, .. } = self
            && let Some(&last) = slots.last()
        {
            slots.extend(prefix..count.min(last.saturating_add(1)));
        }
        slots
    }

    // An absent slot in an exact call is missing. Beyond a spread it may
    // be present, and is covered by the unresolved expansion instead.
    pub(super) fn is_determined(self, index: usize) -> bool {
        match self {
            Self::Exact => true,
            Self::Spread { prefix, .. } => index < prefix,
        }
    }

    // A finite tuple contributes exact slots. An unbounded list can only
    // be checked positionally once it reaches a homogeneous or open tail.
    fn expand<'s>(
        &mut self,
        args: &mut Vec<(Expr<'s>, Ty)>,
        site: Expr<'s>,
        list: Ty,
        resolved: Option<&Signature>,
    ) {
        if let Tuple(items) = list {
            args.extend(items.into_iter().map(|t| (site, t)));
            return;
        }
        if let Self::Spread { suffix_start, .. } = self {
            *suffix_start = args.len();
            return;
        }
        if let Some(target) = resolved
            && target.sig.requires.is_empty()
            && args.len() >= target.minimum
        {
            let count = target.sig.args.len();
            match target.tail {
                Tail::Open | Tail::Positional if args.len() >= count => return,
                // A spread may be empty, so it cannot supply a generic witness.
                Tail::Repeated
                    if args.len() >= count.saturating_sub(1) && target.sig.vars.is_empty() =>
                {
                    let element = match list {
                        Array(t) => *t,
                        _ => Unknown,
                    };
                    args.push((site, element));
                    return;
                }
                _ => {}
            }
        }
        *self = Self::Spread {
            prefix: args.len(),
            suffix_start: args.len(),
        };
    }
}

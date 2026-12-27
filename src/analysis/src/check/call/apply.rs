//! Check a resolved call, including substitutions, requirements and writes.
use super::*;
pub(super) struct Application<'s, 'a> {
    pub args: Vec<(Expr<'s>, Ty)>,
    pub numeric_context: bool,
    pub read: Option<usize>,
    pub parameters: &'a [String],
    pub mutates: BTreeSet<usize>,
    pub positions: Positions,
}
enum Alignment<'a> {
    FromStart(&'a [String], Option<usize>),
    FromEnd,
}

impl Check<'_> {
    pub(super) fn apply_call(
        &mut self,
        n: Expr<'_>,
        name: &str,
        target: Signature,
        call: Application<'_, '_>,
    ) -> Ty {
        let Signature {
            tail,
            minimum: min,
            mut sig,
            inferred,
        } = target;
        let Application {
            numeric_context,
            read,
            args,
            parameters,
            mutates,
            positions,
        } = call;
        let name = if name.is_empty() { "callback" } else { name };
        if let Positions::Spread {
            prefix,
            suffix_start,
        } = positions
        {
            let partial = sig.subst(&Bindings::new());
            self.check_inputs(
                name,
                &args[..prefix],
                &partial.args,
                numeric_context,
                Alignment::FromStart(parameters, read),
            );
            // Condition on a valid total arity only for type diagnostics.
            // Never use these positions to discharge a proof or bind a generic.
            if tail == Tail::Fixed {
                let count = sig.args.len();
                if args.len() > count {
                    self.out.emit(
                        n.span(),
                        "ArityMismatch",
                        format!(
                            "{name} expects {min}..{count} arguments, got at least {}",
                            args.len()
                        ),
                    );
                } else if count == min && suffix_start < args.len() && sig.vars.is_empty() {
                    self.check_inputs(
                        name,
                        &args[suffix_start..],
                        &partial.args,
                        numeric_context,
                        Alignment::FromEnd,
                    );
                }
            }
            if !sig.requires.is_empty() {
                self.out.emit(
                    n.span(),
                    "Unproven",
                    "list expansion prevents proving call requirements",
                );
            }
            self.out.emit(
                n.span(),
                "Unchecked",
                "argument count depends on list expansion",
            );
            self.invalidate_writes(n, &args, positions.writes(args.len(), mutates));
            if let Some(effects) = &sig.effects {
                self.observe(n, name, effects);
            }
            self.unknown_effect();
            return partial.ret;
        }
        if args.len() < min || (tail == Tail::Fixed && args.len() > sig.args.len()) {
            self.out.emit(
                n.span(),
                "ArityMismatch",
                format!(
                    "{name} expects {min}..{} arguments, got {}",
                    sig.args.len(),
                    args.len()
                ),
            )
        }
        if tail == Tail::Repeated
            && let Some(last) = sig.args.last().cloned()
        {
            sig.args.resize(args.len().max(sig.args.len()), last);
        }
        // Only the outer signature binds variables. In a callback its
        // free variables are rigid parameters of the enclosing function.
        let applied = if sig.vars.is_empty() {
            sig
        } else {
            let mut bindings = Bindings::new();
            for ((_, got), want) in args.iter().zip(&sig.args) {
                want.bind(got, &mut bindings)
            }
            // Reading beyond @_ yields undef. Explicit optional arguments
            // may have a different default, and a spread returned above.
            if tail == Tail::Positional {
                for absent in sig.args.iter().skip(args.len()) {
                    absent.bind(&Undef, &mut bindings);
                }
            }
            for key in &sig.vars {
                if (key.starts_with("..") || key.starts_with('!'))
                    && matches!(bindings.get(key), None | Some(Unknown))
                {
                    self.out.emit(
                        n.span(),
                        if key.starts_with("..") {
                            "RowMismatch"
                        } else {
                            "Unproven"
                        },
                        format!("cannot infer {key}"),
                    );
                }
            }
            let applied = sig.subst(&bindings);
            self.effect_application(n, name, &sig, &bindings, &applied);
            applied
        };
        for goal in &applied.requires {
            if let crate::types::Judgment::Condition(s) = goal {
                let value = order::apply(s, parameters, &args);
                if !self.body.flow.facts.proves(&value) {
                    self.out.emit(
                        n.span(),
                        "Unproven",
                        format!("{name} requires {s}, cannot establish {value}"),
                    )
                }
            } else {
                self.out.require(n.span(), goal, &self.given);
            }
        }
        self.check_inputs(
            name,
            &args,
            &applied.args,
            numeric_context,
            Alignment::FromStart(parameters, read),
        );
        self.invalidate_writes(n, &args, mutates);
        if let Some(effects) = &applied.effects {
            self.observe(n, name, effects);
        } else {
            self.unknown_effect();
        }
        if let Some(t) = inferred {
            self.expect(n, &applied.ret, &t, "derived result");
            return *t;
        }
        if let Constraint(base, p) = applied.ret {
            // Facts about aliases can go stale. Export only relations to constants.
            let post = order::apply(&p, parameters, &args);
            let stable = post
                .split("&&")
                .filter(|c| !c.contains('?') && !c.replace("$_", "").contains('$'))
                .map(str::trim)
                .collect::<Vec<_>>()
                .join(" && ");
            return if stable.is_empty() {
                *base
            } else {
                Constraint(base, stable)
            };
        }
        applied.ret
    }

    pub(super) fn invalidate_writes(
        &mut self,
        n: Expr<'_>,
        args: &[(Expr<'_>, Ty)],
        mutates: BTreeSet<usize>,
    ) {
        for i in mutates {
            if let Some((arg, actual)) = args.get(i) {
                // The write summary describes named parameters and local
                // copies extracted from @_. A write through a reference can
                // reach the caller, but assigning to a copied number cannot.
                if matches!(actual.defined(), Int | Num | Str | Bool | Never) {
                    continue;
                }
                let identity = self.instance(*arg);
                self.escaped(*arg, !actual.uncertain());
                // A method mutating the referent does not rebind a lexical
                // passed as its invocant. Preserve only dispatch, not fields.
                if i == 0
                    && n.kind() == "method_call_expression"
                    && arg.kind() == "scalar"
                    && let Some(class) = identity
                    && let Some(slot) = self.env.get_mut(&self.program.binding(*arg))
                {
                    slot.shape = Some(std::sync::Arc::new(relations::Shape::Instance(class)));
                }
            }
        }
    }

    fn check_inputs(
        &mut self,
        name: &str,
        args: &[(Expr<'_>, Ty)],
        expected: &[Ty],
        numeric_context: bool,
        alignment: Alignment<'_>,
    ) {
        let offset = match alignment {
            Alignment::FromStart(..) => 0,
            Alignment::FromEnd => expected.len() - args.len(),
        };
        for (i, ((node, actual), expected)) in args.iter().zip(&expected[offset..]).enumerate() {
            let i = offset + i;
            if let Alignment::FromStart(_, Some(slot)) = alignment
                && slot == i
                && self.readable(*node, actual, expected)
            {
                continue;
            }
            if *expected == Interpolated {
                self.interpolate(*node, actual);
                continue;
            }
            // An inferred numeric demand can use the same digit evidence as
            // arithmetic at the call site. Explicit contracts still check storage.
            if numeric_context
                && *expected == Num
                && actual.defined() == *actual
                && self.numeric_text(*node)
            {
                continue;
            }
            let specialized;
            let expected = if let Constraint(base, p) = expected {
                match alignment {
                    Alignment::FromStart(parameters, _) => {
                        specialized = Constraint(base.clone(), order::apply(p, parameters, args));
                        &specialized
                    }
                    Alignment::FromEnd => base.as_ref(),
                }
            } else {
                expected
            };
            self.check_arg(
                *node,
                expected,
                actual,
                &format!("argument {} of {name}", i + 1),
            )
        }
    }
}

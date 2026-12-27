use super::*;
use crate::types::Sig;
impl Check<'_> {
    pub(super) fn closure(&mut self, n: Expr<'_>, params: &[Ty]) -> Ty {
        self.closure_in_context(n, params, None)
    }

    pub(super) fn closure_in_context(
        &mut self,
        n: Expr<'_>,
        params: &[Ty],
        ret: Option<&Ty>,
    ) -> Ty {
        let Some(block) = n.field("body") else {
            return Unknown;
        };
        let context = self
            .body
            .callback
            .inputs
            .remove(&n.span().start)
            .filter(|_| params.is_empty() && ret.is_none() && n.header().is_none());
        let params = context.as_deref().unwrap_or(params);
        // An explicit callback context takes precedence. Otherwise a
        // tail relay can supply the exact unbound input positions.
        let relay = if params.is_empty()
            && context.is_none()
            && ret.is_none()
            && n.header().is_none()
            && n.child("signature").is_none()
            && n.kind() == "anonymous_subroutine_expression"
        {
            self.program
                .forwarding_call(block)
                .and_then(|(name, offset)| self.lookup(name)?.forwarded_inputs(offset))
        } else {
            None
        };
        let params = relay.unwrap_or(params);
        let callback = self
            .body
            .closure(n.kind() == "subroutine_declaration_statement");
        let outer = std::mem::replace(&mut self.body, callback);
        let env = self.env.clone();
        if n.kind() == "anonymous_subroutine_expression" {
            self.body.flow.track_captures(&env);
        }
        let parameters = index::params(n);
        let mut annotation = n.header().and_then(|_| {
            self.annotations
                .signature(n.span().start)
                .map_err(|e| self.out.emit(n.span(), "InvalidSignature", e))
                .ok()
        });
        if let Some(sig) = &mut annotation {
            for (param, expected) in sig.args.iter_mut().zip(params) {
                if *param == Unknown {
                    *param = expected.clone();
                }
            }
        }
        let mut args = vec![];
        let scope = annotation.as_ref().map(|sig| {
            if parameters.len() != sig.args.len() {
                self.out.emit(
                    n.span(),
                    "SignatureArity",
                    format!(
                        "{} parameter(s), {} annotated",
                        parameters.len(),
                        sig.args.len()
                    ),
                );
            }
            self.body.result.expected = (sig.ret != Unknown).then(|| sig.ret.clone());
            std::mem::replace(&mut self.given, sig.requires.clone())
        });
        let inputs = annotation.as_ref().map_or(params, |sig| &sig.args);
        // Each anonymous sub owns its own @_, even inside another sub.
        self.env.remove(&Binding::Named("@_".into()));
        let implicit = annotation.is_none() && n.child("signature").is_none();
        self.body.callback.prefix = inputs.len();
        let open = implicit && ret.is_none() && (inputs.is_empty() || context.is_some());
        self.body.params.open = open;
        if implicit && (!inputs.is_empty() || !open) {
            args.extend_from_slice(inputs);
            self.bind_arguments(n, inputs);
        }
        for (i, p) in parameters.iter().enumerate() {
            let t = inputs.get(i).cloned().unwrap_or(Unknown);
            if let Some(v) = p.child("scalar") {
                if let Some(default) = p.field("default") {
                    let actual = self.expr(default);
                    self.check_arg(default, &t, &actual, "default argument")
                }
                self.body.params.declared_inputs.insert(v.span().start, i);
                self.define(v, Some(t.clone()), t.clone())
            }
            args.push(t)
        }
        self.body.result.literal_hint = ret.cloned();
        let tail = self.block(block, true);
        let writes = if n.kind() == "anonymous_subroutine_expression" {
            self.capture_writes(n, &env)
        } else {
            BTreeMap::new()
        };
        self.check_effects(
            n,
            "callback",
            annotation.as_ref().and_then(|s| s.effects.as_ref()),
        );
        let mut body = std::mem::replace(&mut self.body, outer);
        if body.probe.is_some() {
            self.body.probe = body.probe.take();
        }
        self.env = env;
        if !writes.is_empty() {
            self.body.callback.writes.insert(n.span().start, writes);
        }
        if let Some(given) = scope {
            self.given = given;
        }
        let mut sig = annotation.unwrap_or(Sig {
            implicit_args: open,
            requires: vec![],
            args,
            vars: vec![],
            ret: Unknown,
            effects: None,
        });
        if sig.ret == Unknown {
            sig.ret = body.result.join_tail(tail)
        }
        if n.header().is_none_or(|h| h.effects.is_none()) {
            sig.effects = body.effects.inferred();
        }
        Fn(Box::new(sig))
    }
    pub(super) fn match_arms(&mut self, n: Expr<'_>, args: &[Expr<'_>]) -> Ty {
        if args.len() < 3 || args.len().is_multiple_of(2) {
            self.out.emit(
                n.span(),
                "InvalidMatch",
                "expected a value and class/handler pairs",
            );
            return Unknown;
        }
        let value = self.expr(args[0]);
        let arms = match &value {
            Union(xs) => xs.as_slice(),
            ty => std::slice::from_ref(ty),
        };
        let mut missing = BTreeMap::<&str, Ty>::new();
        for arm in arms {
            let Some(name) = arm.class_name() else {
                self.out.emit(
                    args[0].span(),
                    "InvalidMatch",
                    "expected a union of package types",
                );
                return Unknown;
            };
            missing
                .entry(name)
                .and_modify(|t| *t = t.clone().join(arm.clone()))
                .or_insert_with(|| arm.clone());
        }
        if missing.is_empty() {
            self.out.emit(
                args[0].span(),
                "InvalidMatch",
                format!("expected a package instance, got {value}"),
            );
            return Unknown;
        }
        let mut result = Never;
        for pair in args[1..].as_chunks::<2>().0 {
            let tag = pair[0].text().trim_matches(['\'', '"']);
            let Some(object) = missing.remove(tag) else {
                self.out.emit(
                    pair[0].span(),
                    "InvalidArm",
                    format!("unknown or repeated class {tag}"),
                );
                continue;
            };
            if pair[1].kind() != "anonymous_subroutine_expression" {
                self.out
                    .emit(pair[1].span(), "InvalidArm", "expected a subroutine");
                continue;
            }
            if let Fn(sig) = self.closure(pair[1], std::slice::from_ref(&object)) {
                if let [parameter] = sig.args.as_slice() {
                    self.check_arg(pair[1], parameter, &object, "match handler argument");
                } else {
                    self.out.emit(
                        pair[1].span(),
                        "ArityMismatch",
                        format!("expected one object for {tag}"),
                    )
                }
                if let Some(effects) = sig.effects {
                    self.observe(pair[1], tag, &effects)
                } else {
                    self.unknown_effect()
                }
                result = result.join(sig.ret)
            }
        }
        if !missing.is_empty() {
            self.out.emit(
                n.span(),
                "NonExhaustive",
                format!(
                    "missing {}",
                    missing.into_keys().collect::<Vec<_>>().join(", ")
                ),
            )
        }
        result
    }
}

use super::*;
use crate::types::Sig;
impl Check<'_> {
    pub(super) fn closure(&mut self, n: Expr<'_>, params: &[Ty]) -> Ty {
        let Some(block) = n.field("body") else {
            return Unknown;
        };
        let context = self
            .body
            .callback_inputs
            .remove(&n.span().start)
            .filter(|_| params.is_empty() && n.header().is_none());
        let params = context.as_deref().unwrap_or(params);
        let outer = std::mem::take(&mut self.body);
        self.body.preview = outer.preview;
        // A lexical receiver keeps its identity inside a closure. @_ is fresh.
        self.body.invocant = outer.invocant.filter(|id| !outer.stores.contains(id));
        if n.kind() == "subroutine_declaration_statement" {
            self.body.probe = outer.probe.clone();
        }
        let env = self.env.clone();
        let parameters = index::params(n);
        let annotation = n.header().and_then(|h| {
            crate::signature::contract::signature(h, self.names, &self.params)
                .map_err(|e| self.out.emit(n.span(), "InvalidSignature", e))
                .ok()
        });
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
            self.body.expected = (sig.ret != Unknown).then(|| sig.ret.clone());
            (
                std::mem::replace(&mut self.params, sig.vars.clone()),
                std::mem::replace(&mut self.given, sig.requires.clone()),
            )
        });
        let inputs = annotation.as_ref().map_or(params, |sig| &sig.args);
        // Each anonymous sub owns its own @_, even inside another sub.
        self.env.remove(&Binding::Named("@_".into()));
        let implicit = annotation.is_none() && n.child("signature").is_none();
        self.body.callback_prefix = inputs.len();
        self.body.open_arguments = implicit && (inputs.is_empty() || context.is_some());
        if implicit && !inputs.is_empty() {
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
                self.define(v, Some(t.clone()), t.clone())
            }
            args.push(t)
        }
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
            self.body.callbacks.insert(n.span().start, writes);
        }
        if let Some((params, given)) = scope {
            self.params = params;
            self.given = given;
        }
        let mut sig = annotation.unwrap_or(Sig {
            implicit_args: implicit && (args.is_empty() || context.is_some()),
            requires: vec![],
            args,
            vars: vec![],
            ret: Unknown,
            effects: None,
        });
        if sig.ret == Unknown {
            sig.ret = body.result_type(tail)
        }
        if n.header().is_none_or(|h| h.effects.is_none()) && !body.uncertain {
            sig.effects = Some(body.effects);
        }
        Fn(Box::new(sig))
    }
    pub(super) fn match_arms(&mut self, n: Expr<'_>, args: &[Expr<'_>]) -> Ty {
        if args.len() < 3 || args.len() % 2 == 0 {
            self.out.emit(
                n.span(),
                "InvalidMatch",
                "expected a value and tag/handler pairs",
            );
            return Unknown;
        }
        let value = self.expr(args[0]);
        let (family, arguments) = match &value {
            Data(name, args) => (name.as_str(), args.as_slice()),
            Named(name) => (name.as_str(), &[][..]),
            _ => ("", &[][..]),
        };
        let prefix = format!("#{family}::");
        let mut missing = self
            .idx
            .keys()
            .filter_map(|k| k.strip_prefix(&prefix))
            .collect::<BTreeSet<_>>();
        if missing.is_empty() {
            self.out.emit(
                args[0].span(),
                "InvalidMatch",
                format!("expected a tagged value, got {value}"),
            );
            return Unknown;
        }
        let mut result = Never;
        for pair in args[1..].as_chunks::<2>().0 {
            let tag = pair[0].text().trim_matches(['\'', '"']);
            if !missing.remove(tag) {
                self.out.emit(
                    pair[0].span(),
                    "InvalidArm",
                    format!("unknown or repeated tag {tag}"),
                );
                continue;
            }
            let constructor = self.idx.get(&format!("{prefix}{tag}")).unwrap();
            if pair[1].kind() != "anonymous_subroutine_expression" {
                self.out
                    .emit(pair[1].span(), "InvalidArm", "expected a subroutine");
                continue;
            }
            let bindings = constructor
                .sig
                .vars
                .iter()
                .cloned()
                .zip(arguments.iter().map(|a| a.clone().unwrap_or(Never)))
                .collect();
            let payload = constructor.sig.subst(&bindings).args;
            if let Fn(sig) = self.closure(pair[1], &payload) {
                if sig.args.len() != constructor.minimum {
                    self.out.emit(
                        pair[1].span(),
                        "ArityMismatch",
                        format!("wrong payload count for {tag}"),
                    )
                }
                if let Some(effects) = sig.effects {
                    self.observe(pair[1], tag, &effects)
                } else {
                    self.body.uncertain = true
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
                    missing.into_iter().collect::<Vec<_>>().join(", ")
                ),
            )
        }
        result
    }
}

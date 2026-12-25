pub(super) mod api;
mod append;
mod apply;
mod arguments;
pub(super) mod builtins;
mod demands;
mod dispatch;
pub(super) mod external;
mod io;
mod library;
mod named;
mod splice;
mod template;
use super::*;
use crate::index::Function;
impl Check<'_> {
    pub(super) fn lookup(&self, name: &str) -> Option<Function> {
        let key = self
            .imports
            .get(name)
            .cloned()
            .unwrap_or_else(|| qualify(&self.pkg, name));
        self.idx
            .get(&key)
            .or_else(|| self.idx.get(&format!("{}::{name}", self.pkg)))
            .cloned()
    }
    pub(super) fn call<'s>(&mut self, n: Expr<'s>, direct: Option<(&str, &[Expr<'s>])>) -> Ty {
        let method = n.kind() == "method_call_expression";
        let name = if let Some((name, _)) = direct {
            name
        } else if method {
            n.get("method")
        } else {
            n.get("function")
        };
        let name = if method {
            name
        } else {
            name.strip_prefix("CORE::").unwrap_or(name)
        };
        if let Some(probe) = &mut self.body.probe
            && (!method
                || probe.on_receiver(
                    n.field("invocant")
                        .and_then(|v| self.env.get(&self.program.binding(v))),
                ))
        {
            probe.record(name, &self.env);
        }
        let nodes = if let Some((_, args)) = direct {
            args.to_vec()
        } else {
            n.field("arguments").map_or_else(Vec::new, Expr::list)
        };
        if !method
            && nodes.is_empty()
            && let Some(t) = self.constant(name)
        {
            return t.clone();
        }
        if !method
            && matches!(name, "exists" | "defined")
            && nodes.len() == 1
            && nodes[0].kind() == "hash_element_expression"
        {
            self.probe_element(nodes[0]);
            return Bool;
        }
        if !method && name == "resolve" {
            if let Some(raw) = n
                .contracts()
                .and_then(|s| s.validations.get(&n.span().start))
            {
                if !nodes.is_empty() {
                    self.out.emit(
                        n.span(),
                        "ArityMismatch",
                        "resolve takes no value arguments",
                    )
                }
                match crate::signature::contract::value(raw, self.names, &self.params) {
                    Ok(t) => match index::dictionary::resolve(self.names, &t) {
                        Ok((_, goals)) => {
                            for goal in goals {
                                self.out.require(n.span(), &goal, &self.given)
                            }
                            return t;
                        }
                        Err(e) => self.out.emit(n.span(), "Unproven", e),
                    },
                    Err(e) => self.out.emit(n.span(), "InvalidType", e),
                }
                return Unknown;
            }
        }
        if !method && name == "validate" {
            if let Some(raw) = n
                .contracts()
                .and_then(|s| s.validations.get(&n.span().start))
            {
                for x in &nodes {
                    self.scalar(*x);
                }
                if nodes.len() != 1 {
                    self.out
                        .emit(n.span(), "ArityMismatch", "validate requires one value")
                }
                return crate::signature::contract::value(
                    &format!("Result<{raw}, ValidationError>"),
                    self.names,
                    &self.params,
                )
                .unwrap_or_else(|e| {
                    self.out.emit(n.span(), "InvalidType", e);
                    Unknown
                });
            }
        }
        if !method && name == "decide" {
            if let Some((arg, domain, _)) = self.decision(n) {
                let ty = self.scalar(arg);
                self.check_arg(arg, &domain, &ty, "predicate");
                return Bool;
            }
        }
        if !method && name == "match" {
            return self.match_arms(n, &nodes);
        }
        if !method && matches!(name, "push" | "unshift") && !nodes.is_empty() {
            self.append(n, name, &nodes);
            return Int;
        }
        // The Perl grammar can parse CONSTANT - OTHER as a prefix call
        // with a dash-prefixed option before it knows the constant table.
        if n.kind() == "ambiguous_function_call_expression"
            && let Some(value) = self.constant(name).cloned()
            && nodes.len() == 1
            && nodes[0].text().starts_with('-')
        {
            let rhs = self.expr(nodes[0]);
            return rules::binary("-", value, rhs, &self.given);
        }
        let mut numeric_context = false;
        let mut mutates = BTreeSet::new();
        let mut parameters = vec![];
        let mut unmatched = false;
        let mut variadic = false;
        let mut inferred = None;
        let mut retry = None;
        let mut effect_key = None;
        let mut interface = None;
        let mut owner = None;
        let mut demands = None;
        let mut args = vec![];
        let resolved = if method {
            let Some(receiver) = n.field("invocant") else {
                return Unknown;
            };
            if receiver.kind() == "bareword" {
                if let Some(t) =
                    self.named_arguments(receiver, &qualify(receiver.text(), name), &nodes)
                {
                    return t;
                }
            }
            let factory = receiver.kind() == "bareword"
                && receiver.text().contains("::")
                && api::function(receiver.text())
                    .is_some_and(|s| s.starts_with('@') && !s.contains('/'))
                && !self.idx.get(receiver.text()).is_some_and(|f| f.annotated);
            let recv = if factory {
                self.call(receiver, Some((receiver.text(), &[])))
            } else if receiver.kind() == "bareword" {
                Str
            } else {
                self.expr(receiver)
            };
            let pkg =
                if factory && let Some(index::Instance::Fixed(class)) = self.instance(receiver) {
                    Some(class)
                } else {
                    self.receiver(receiver, &recv)
                };
            interface = pkg.as_deref().and_then(|cls| self.api_method(cls, name));
            owner = pkg.clone();
            effect_key = pkg.as_ref().map(|pkg| qualify(pkg, name));
            args.push((receiver, recv));
            let dispatch = if name.starts_with("SUPER::") {
                Some(self.pkg.as_str())
            } else {
                pkg.as_deref()
            };
            let next;
            let member = if name == "next::method"
                && !self.body.routine.is_empty()
                && dispatch == Some(&self.pkg)
            {
                next = format!("SUPER::{}", self.body.routine);
                next.as_str()
            } else {
                name
            };
            dispatch
                .and_then(|class| self.hierarchy.resolve(&self.idx, class, member))
                .map(|f| {
                    if f.annotated {
                        interface = None;
                    }
                    let specialized;
                    let f = if f.generated.is_some() {
                        if f.generated == Some(index::Accessor::ReadOnlySetter) {
                            self.out.emit(
                                n.span(),
                                "TypeMismatch",
                                format!("{name} is a read-only setter"),
                            );
                        }
                        specialized = self.accessor(f, receiver, &args[0].1, name, &nodes);
                        &specialized
                    } else {
                        f
                    };
                    let mut sig = f.sig.clone();
                    // A virtual call may reach an override of a throwing
                    // base implementation. Only a contract or a direct
                    // dispatch can establish that control never returns.
                    if sig.ret == Never
                        && !f.annotated
                        && !name.starts_with("SUPER::")
                        && !interface.is_some_and(|s| s.split('/').next() == Some("Never"))
                        && (factory
                            || receiver.kind() != "bareword"
                                && crate::extension::literal(receiver).is_none())
                    {
                        sig.ret = Unknown;
                        sig.effects = None;
                    }
                    if let Some(key) = n.field("method") {
                        self.symbol(key, Fn(Box::new(sig.clone())), f.def.clone(), false)
                    }
                    if let Some(result) = &f.instance {
                        let class = match result {
                            index::Instance::Fixed(_) => Some(result.clone()),
                            index::Instance::Invocant => self
                                .instance(receiver)
                                .or_else(|| pkg.clone().map(index::Instance::Fixed)),
                        };
                        if let Some(class) = class {
                            self.remember_instance(n, class)
                        }
                    }
                    numeric_context = !f.annotated;
                    self.body.recursive |=
                        self.body.definition == Some(f.def.span.start) && self.path == f.def.file;
                    demands = Some(f.demands.clone());
                    parameters = f.parameters.clone();
                    mutates.clone_from(&f.mutates);
                    variadic = f.variadic;
                    (f.minimum, sig)
                })
        } else if n.kind() == "coderef_call_expression" {
            if let Some(var) = n.first() {
                let callee = self.expr(var);
                match callee {
                    Fn(sig) => {
                        variadic = sig.implicit_args;
                        Some((if variadic { 0 } else { sig.args.len() }, *sig))
                    }
                    Var(_) => self.given.iter().find_map(|j| match j {
                        crate::types::Judgment::Subtype(left, Fn(sig)) if *left == callee => {
                            Some((sig.args.len(), *sig.clone()))
                        }
                        _ => None,
                    }),
                    _ => None,
                }
            } else {
                None
            }
        } else {
            let local = if n.get("function").starts_with("CORE::") {
                None
            } else {
                self.lookup(name).or_else(|| {
                    if !index::objects::installer(name) {
                        return None;
                    }
                    self.idx
                        .get(&format!("#install:{}:{}", self.path, n.span().start))
                        .cloned()
                })
            };
            if let Some(f) = &local {
                // Only a fixed result survives ordinary function syntax.
                if let Some(class @ index::Instance::Fixed(_)) = &f.instance {
                    self.remember_instance(n, class.clone());
                }
                numeric_context = !f.annotated;
                mutates.clone_from(&f.mutates);
                self.body.recursive |=
                    self.body.definition == Some(f.def.span.start) && self.path == f.def.file;
                demands = Some(f.demands.clone());
                parameters = f.parameters.clone()
            }
            let qualified = self
                .imports
                .get(name)
                .cloned()
                .unwrap_or_else(|| qualify(&self.pkg, name));
            if let Some(t) = self.named_arguments(n, &qualified, &nodes) {
                return t;
            }
            if !local.as_ref().is_some_and(|f| f.annotated) {
                interface = api::function(&qualified);
            }
            effect_key = Some(qualified.clone());
            // Explicit source contracts take precedence over external models.
            variadic = local.as_ref().is_some_and(|f| f.variadic);
            let mut chosen = local.as_ref().map(|f| (f.minimum, f.sig.clone()));
            if !local.as_ref().is_some_and(|f| f.annotated) {
                match self.rules.call(&qualified, &nodes, None, self.names) {
                    Ok(model) => {
                        if model.modeled {
                            interface = None;
                            numeric_context = false;
                            variadic = false;
                            chosen = model.signature.map(|sig| (sig.args.len(), sig));
                            inferred = model.result;
                            unmatched = chosen.is_none() && inferred.is_none();
                        }
                        if self.rules.typed_calls(&qualified) {
                            retry = Some(qualified);
                        }
                    }
                    Err(e) => {
                        self.out.emit(n.span(), "InvalidDerivation", e);
                        return Unknown;
                    }
                }
            }
            chosen
        };
        if resolved.is_none()
            && !method
            && direct.is_some()
            && inferred.is_none()
            && !unmatched
            && retry.is_none()
            && !self.imports.contains_key(name)
        {
            if let Some(t) = self.builtin(n, name, &nodes) {
                return t;
            }
            if interface.is_none() {
                interface = api::builtin(name);
            }
        }
        if resolved.is_none()
            && direct.is_some()
            && !unmatched
            && inferred.is_none()
            && retry.is_none()
        {
            if let Some(result) = self.assumed_call(n, name, &nodes) {
                return result;
            }
        }
        let Some(spread) = self.arguments(name, &nodes, variadic, resolved.as_ref(), &mut args)
        else {
            return Never;
        };
        if n.kind() == "coderef_call_expression"
            && let Some(site) = n.first()
        {
            self.invoke_callback(site);
        }
        for (arg, ty) in &args {
            if matches!(ty, Fn(_)) {
                self.invoke_callback(*arg);
            }
        }
        let mut extra = Effects::default();
        if let Some(key) = &effect_key {
            match self
                .rules
                .emissions(key, &nodes, &args[usize::from(method)..])
            {
                Ok(rows) => {
                    for (label, steps) in rows {
                        extra.labels.insert(label.clone());
                        self.out.evidence.push(crate::Evidence {
                            span: n.span(),
                            goal: format!("{key} emits {label}"),
                            steps,
                        });
                    }
                }
                Err(e) => {
                    self.body.uncertain = true;
                    self.out.emit(n.span(), "InvalidDerivation", e);
                }
            }
        }
        let mut resolved = resolved;
        if let Some(key) = retry {
            match self.rules.call(&key, &nodes, Some(&args), self.names) {
                Ok(model) if model.modeled => {
                    interface = None;
                    variadic = false;
                    inferred = model.result;
                    resolved = model.signature.map(|s| (s.args.len(), s));
                    unmatched = inferred.is_none() && resolved.is_none();
                }
                Ok(_) => {}
                Err(e) => {
                    self.out.emit(n.span(), "InvalidDerivation", e);
                    return Unknown;
                }
            }
        }
        if !extra.is_empty() {
            if let Some((_, sig)) = &mut resolved {
                if let Some(es) = &mut sig.effects {
                    es.extend(&extra);
                } else {
                    self.observe(n, name, &extra);
                }
            } else {
                self.observe(n, name, &extra);
            }
        }
        if !method && n.kind() != "coderef_call_expression" {
            // Publish the final type after rules that depend on argument types.
            let signature = resolved.as_ref().map(|(_, s)| s.clone()).or_else(|| {
                inferred.clone().map(|ret| crate::types::Sig {
                    implicit_args: false,
                    requires: vec![],
                    vars: vec![],
                    args: args.iter().map(|(_, t)| t.clone()).collect(),
                    ret,
                    effects: None,
                })
            });
            if let (Some(mut sig), Some(key)) = (signature, n.field("function")) {
                if let Some(t) = &inferred {
                    sig.ret = t.clone()
                }
                let def = self
                    .lookup(name)
                    .map(|f| f.def)
                    .unwrap_or_else(|| Location {
                        file: self.path.into(),
                        span: key.span(),
                    });
                self.symbol(key, Fn(Box::new(sig)), def, false)
            }
        }
        if resolved.is_none()
            && !unmatched
            && inferred.is_none()
            && let Some(model) = effect_key
                .as_deref()
                .and_then(|key| external::model(key, method))
        {
            let open = self.body.open_arguments && nodes.iter().any(|v| v.text() == "@_");
            return self.library_call(n, model, &args[usize::from(method)..], spread || open);
        }
        if let Some(spec) = interface
            && !unmatched
            && inferred.is_none()
            && let Some(value) = self.interface_result(
                n,
                spec,
                &args[usize::from(method)..],
                owner.as_deref(),
                resolved.as_ref().map(|(_, sig)| &sig.ret),
                spread || self.body.open_arguments && nodes.iter().any(|v| v.text() == "@_"),
            )
            && resolved.is_none()
        {
            return value;
        }
        if let Some(mut target) = resolved {
            if method
                && numeric_context
                && !spread
                && let Some(class) = owner.as_deref()
            {
                self.apply_postconditions(n, class, name, &args, &mut target.1.ret);
            }
            if !spread && let Some(req) = demands {
                self.check_demands(n, &req, &args);
            }
            return self.apply_call(
                n,
                name,
                target,
                apply::Application {
                    numeric_context,
                    args,
                    parameters,
                    mutates,
                    inferred,
                    variadic,
                    spread,
                },
            );
        }
        if let Some(t) = inferred {
            self.body.uncertain = true;
            return t;
        }
        if unmatched {
            return self.unresolved(n, &args, format!("no rule matches the arguments of {name}"));
        }
        if method {
            if name == "can" && args.len() == 2 && !spread {
                // UNIVERSAL::can returns an unbound code reference or undef.
                // Retain the invocant parameter. No purity assumption for an
                // external override, nor a fixed signature for dynamic names.
                self.body.uncertain = true;
                let target = effect_key
                    .as_deref()
                    .and_then(|k| k.strip_suffix("::can"))
                    .zip(crate::extension::literal(args[1].0))
                    .and_then(|(pkg, method)| self.hierarchy.method(&self.idx, pkg, method));
                let loaded = target.is_some()
                    && n.field("invocant").is_some_and(|v| {
                        v.kind() == "bareword"
                            && self.body.required_package.as_deref() == Some(v.text())
                    });
                let sig = target.map_or_else(
                    || crate::types::Sig {
                        implicit_args: true,
                        requires: vec![],
                        vars: vec![],
                        args: vec![],
                        ret: Unknown,
                        effects: None,
                    },
                    |f| f.sig.clone(),
                );
                let code = Fn(Box::new(sig));
                return if loaded { code } else { code.nullable() };
            }
            if matches!(name, "isa" | "DOES") && args.len() == 2 {
                // UNIVERSAL returns a truth value. An override outside this
                // workspace may have effects, so never infer purity here.
                self.body.uncertain = true;
                return Bool;
            }
            if !spread
                && crate::rules::identifier(name)
                && self.demand(args[0].0, &args[0].1, Some(name), &args[1..])
            {
                return Unknown;
            }
            return self.unresolved(n, &args[1..], format!("unresolved method {name}"));
        }
        if !spread
            && n.kind() == "coderef_call_expression"
            && let Some(site) = n.first()
            && self.demand(site, &Unknown, None, &args)
        {
            return Unknown;
        }
        match name {
            "defined" | "exists" | "delete" => {
                if name == "delete" {
                    if let Some(field) = nodes.first() {
                        if let Some(base) = field.first() {
                            self.write_binding(
                                self.element_binding(*field, base),
                                field.field("key").map(|k| k.text()),
                                &Undef,
                                true,
                            )
                        }
                    }
                    Unknown
                } else {
                    Bool
                }
            }
            "length" | "int" | "index" | "ord" | "time" => Int,
            "sqrt" | "rand" => Num,
            "uc" | "lc" | "join" | "sprintf" | "ref" => Str,
            "scalar" => args.into_iter().last().map_or(Undef, |(_, v)| v),
            "die" | "exit" => {
                self.body.exits |= name == "exit";
                self.observe(n, name, &Effects::label("Exn"));
                Never
            }
            "say" | "print" | "warn" => {
                self.observe(n, name, &Effects::label("IO"));
                Bool
            }
            "wantarray" => Bool.nullable(),
            // A bare declaration in statement position cannot become an
            // unchecked external call. Local subs and providers resolved above
            // retain their normal Perl call semantics.
            "type" | "refine" | "newtype" | "prove" | "instance" | "effect" | "fact" | "rule"
            | "goal"
                if n.text().strip_prefix(name).is_some_and(|tail| {
                    tail.starts_with(char::is_whitespace) && !tail.trim_start().starts_with('(')
                }) =>
            {
                self.out.emit(
                    n.span(),
                    "Syntax",
                    "expected def, data, impl or where for a declaration",
                );
                self.body.uncertain = true;
                Unknown
            }
            _ => self.unresolved(
                n,
                &args,
                format!(
                    "unresolved call to {}",
                    if name.is_empty() { "coderef" } else { name }
                ),
            ),
        }
    }

    fn unresolved(&mut self, n: Expr<'_>, args: &[(Expr<'_>, Ty)], message: String) -> Ty {
        self.body.uncertain = true;
        self.body.facts = Default::default();
        for (arg, _) in args {
            self.escaped(*arg, false);
        }
        self.out.emit(n.span(), "Unchecked", message);
        Unknown
    }
}

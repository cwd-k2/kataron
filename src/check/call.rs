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
        let nodes = if let Some((_, args)) = direct {
            args.to_vec()
        } else {
            n.field("arguments").map_or_else(Vec::new, Expr::list)
        };
        if !method
            && matches!(name, "exists" | "defined")
            && nodes.len() == 1
            && nodes[0].kind() == "hash_element_expression"
        {
            self.subscript(nodes[0], false, true);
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
            let target = self.array_type(nodes[0]);
            self.forget(&self.program.binding(nodes[0]));
            let base = if nodes[0].text().starts_with("@$") {
                nodes[0].first().and_then(Expr::first).unwrap_or(nodes[0])
            } else {
                nodes[0]
            };
            let flexible =
                self.bound(base).is_none() && self.env.contains_key(&self.program.binding(base));
            let mut added = vec![];
            for x in &nodes[1..] {
                if x.kind() == "conditional_expression" && matches!(target, Array(_)) {
                    let elem = self.produced_element(*x);
                    if let Array(expected) = &target {
                        if !flexible {
                            self.check_arg(*x, expected, &elem, name);
                        }
                    }
                    added.push(elem);
                    continue;
                }
                let t = self.list_value(*x);
                let items = match t {
                    Tuple(xs) => xs,
                    Array(v) if lists::spread_node(*x) => vec![*v],
                    other => vec![other],
                };
                if let Array(elem) = &target {
                    if !flexible {
                        for item in &items {
                            self.check_arg(*x, elem, item, name)
                        }
                    }
                }
                added.extend(items);
            }
            if flexible && matches!(target, Array(_)) {
                for item in &added {
                    self.write_binding(self.program.binding(base), None, item, true);
                }
            }
            if matches!(target, TupleRef(_)) {
                self.out
                    .emit(n.span(), "TypeMismatch", "cannot resize a fixed tuple");
            }
            if let Tuple(mut old) = target {
                if let Some(slot) = self.env.get_mut(&self.program.binding(nodes[0])) {
                    if self.out.storage.contains_key(&slot.def.start) {
                        self.out
                            .emit(n.span(), "TypeMismatch", "cannot resize a fixed tuple");
                    } else {
                        if name == "push" {
                            old.extend(added)
                        } else {
                            added.extend(old);
                            old = added
                        }
                        slot.current = Tuple(old);
                    }
                }
            }
            return Int;
        }
        // The Perl grammar can parse CONSTANT - OTHER as a prefix call
        // with a dash-prefixed option before it knows the constant table.
        if n.kind() == "ambiguous_function_call_expression"
            && self.constants.contains_key(name)
            && nodes.len() == 1
            && nodes[0].text().starts_with('-')
        {
            let rhs = self.expr(nodes[0]);
            return rules::binary("-", self.constants[name].clone(), rhs, &self.given);
        }
        let mut mutates = BTreeSet::new();
        let mut parameters = vec![];
        let mut unmatched = false;
        let mut variadic = false;
        let mut inferred = None;
        let mut retry = None;
        let mut effect_key = None;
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
            let recv = if receiver.kind() == "bareword" {
                Str
            } else {
                self.expr(receiver)
            };
            let pkg = match (receiver.kind(), receiver.text(), &recv) {
                ("bareword", s, _) => Some(s.to_owned()),
                (_, "$self" | "$class", _) => Some(self.pkg.clone()),
                (_, _, Named(n)) => Some(n.clone()),
                _ => None,
            };
            effect_key = pkg.as_ref().map(|pkg| qualify(pkg, name));
            args.push((receiver, recv));
            pkg.and_then(|pkg| self.idx.get(&qualify(&pkg, name)))
                .map(|f| {
                    if let Some(key) = n.field("method") {
                        self.symbol(key, Fn(Box::new(f.sig.clone())), f.def.clone(), false)
                    }
                    mutates.clone_from(&f.mutates);
                    variadic = f.variadic;
                    (f.minimum, f.sig.clone())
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
                self.lookup(name)
            };
            if let Some(f) = &local {
                mutates.clone_from(&f.mutates);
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
            effect_key = Some(qualified.clone());
            // Explicit source contracts take precedence over external models.
            variadic = local.as_ref().is_some_and(|f| f.variadic);
            let mut chosen = local.as_ref().map(|f| (f.minimum, f.sig.clone()));
            if !local.as_ref().is_some_and(|f| f.annotated) {
                match self.rules.call(&qualified, &nodes, None, self.names) {
                    Ok(model) => {
                        if model.modeled {
                            variadic = false;
                            chosen = model.signature.map(|sig| (sig.args.len(), sig));
                            inferred = model.result;
                            unmatched = chosen.is_none() && inferred.is_none();
                        }
                        if self.rules.typed_calls() {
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
        let mut spread = false;
        for &x in &nodes {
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
                if let Some((_, sig)) = &resolved {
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
                return Never;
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
        if let Some((min, sig)) = resolved {
            let name = if name.is_empty() { "callback" } else { name };
            if spread {
                self.body.uncertain = true;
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
                return sig.ret.subst(&Bindings::new());
            }
            if args.len() < min || (!variadic && args.len() > sig.args.len()) {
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
            // Only the outer signature binds variables. In a callback its
            // free variables are rigid parameters of the enclosing function.
            let applied = if sig.vars.is_empty() {
                sig
            } else {
                let mut bindings = Bindings::new();
                for ((_, got), want) in args.iter().zip(&sig.args) {
                    want.bind(got, &mut bindings)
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
            if let Some(effects) = &applied.effects {
                self.observe(n, name, effects);
            } else {
                self.body.uncertain = true;
            }
            for goal in &applied.requires {
                if let crate::types::Judgment::Condition(s) = goal {
                    let value = order::apply(s, &parameters, &args);
                    if !self.body.facts.proves(&value) {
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
            for (i, ((node, actual), expected)) in args.iter().zip(&applied.args).enumerate() {
                let specialized;
                let expected = if let Constraint(base, p) = expected {
                    specialized = Constraint(base.clone(), order::apply(p, &parameters, &args));
                    &specialized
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
            for i in mutates {
                if let Some((arg, actual)) = args.get(i) {
                    self.escaped(*arg, !actual.uncertain())
                }
            }
            if let Some(t) = inferred {
                self.expect(n, &applied.ret, &t, "derived result");
                return t;
            }
            if let Constraint(base, p) = applied.ret {
                // Facts about aliases can go stale. Export only relations to constants.
                let post = order::apply(&p, &parameters, &args);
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
            return applied.ret;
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
                    .and_then(|(pkg, method)| self.idx.get(&qualify(pkg, method)));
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
                return Fn(Box::new(sig)).nullable();
            }
            if matches!(name, "isa" | "DOES") && args.len() == 2 {
                // UNIVERSAL returns a truth value. An override outside this
                // workspace may have effects, so never infer purity here.
                self.body.uncertain = true;
                return Bool;
            }
            return self.unresolved(n, &args[1..], format!("unresolved method {name}"));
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

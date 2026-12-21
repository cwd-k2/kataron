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
    // A fresh constructor can acquire the expected element type before it escapes.
    pub(super) fn check_arg(&mut self, n: Expr<'_>, want: &Ty, got: &Ty, context: &str) {
        match (n.kind(), want, got) {
            ("anonymous_array_expression", Array(a), Array(b)) => self.expect(n, a, b, context),
            ("anonymous_hash_expression", Hash(a), Record(fields)) => {
                for (t, _) in fields.values() {
                    self.expect(n, a, t, context)
                }
            }
            ("anonymous_hash_expression", Record(expected), Record(fields)) => {
                for (k, (want, opt)) in expected {
                    match fields.get(k) {
                        Some((got, _)) => self.expect(n, want, got, &format!("{context}.{k}")),
                        None if !opt => {
                            self.out
                                .emit(n.span(), "MissingField", format!("missing field {k}"))
                        }
                        _ => {}
                    }
                }
            }
            _ => self.expect(n, want, got, context),
        }
    }
    pub(super) fn call(&mut self, n: Expr<'_>) -> Ty {
        let method = n.kind() == "method_call_expression";
        let name = if method {
            n.get("method")
        } else {
            n.get("function")
        };
        let nodes = if n.kind() == "func1op_call_expression" {
            n.children()
        } else {
            n.field("arguments").map_or_else(Vec::new, Expr::list)
        };
        if !method && name == "match" {
            return self.match_arms(n, &nodes);
        }
        if !method && matches!(name, "push" | "unshift") && !nodes.is_empty() {
            let target = self.array_type(nodes[0]);
            for x in &nodes[1..] {
                let t = self.expr(*x);
                if let Array(elem) = &target {
                    self.expect(*x, elem, &t, name)
                }
            }
            return Int;
        }
        let mut unmatched = false;
        let mut args = vec![];
        let resolved = if method {
            let Some(receiver) = n.field("invocant") else {
                return Unknown;
            };
            if let Some(t) = self.constructor(receiver, name, &nodes) {
                return t;
            }
            let recv = self.expr(receiver);
            let pkg = match (receiver.kind(), receiver.text(), &recv) {
                ("bareword", s, _) => Some(s.to_owned()),
                (_, "$self" | "$class", _) => Some(self.pkg.clone()),
                (_, _, Named(n)) => Some(n.clone()),
                _ => None,
            };
            args.push((receiver, recv));
            pkg.and_then(|pkg| self.idx.get(&qualify(&pkg, name)))
                .map(|f| {
                    if let Some(key) = n.field("method") {
                        self.symbol(key, Fn(Box::new(f.sig.clone())), f.def.clone(), false)
                    }
                    (f.minimum, f.sig.clone())
                })
        } else if n.kind() == "coderef_call_expression" {
            if let Some(var) = n.first() {
                if let Fn(sig) = self.expr(var) {
                    Some((sig.args.len(), *sig))
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            let local = self.lookup(name);
            let qualified = self
                .imports
                .get(name)
                .cloned()
                .unwrap_or_else(|| qualify(&self.pkg, name));
            // Explicit source contracts take precedence over external models.
            let model = if local.as_ref().is_some_and(|f| f.annotated) {
                None
            } else {
                self.rules.call(&qualified, &nodes)
            };
            let chosen = match model {
                Some(Ok(sig)) => Some((sig.args.len(), sig.clone())),
                Some(Err(())) => {
                    unmatched = true;
                    None
                }
                None => local.as_ref().map(|f| (f.minimum, f.sig.clone())),
            };
            if let (Some((_, sig)), Some(key)) = (&chosen, n.field("function")) {
                let def = local.map(|f| f.def).unwrap_or_else(|| Location {
                    file: self.path.into(),
                    span: key.span(),
                });
                self.symbol(key, Fn(Box::new(sig.clone())), def, false);
            }
            chosen
        };
        let mut spread = false;
        for x in nodes {
            if matches!(x.kind(), "array" | "hash") && name != "scalar" {
                self.expr(x);
                spread = true;
                continue;
            }
            let actual = if x.kind() == "anonymous_subroutine_expression" {
                let sig = resolved
                    .as_ref()
                    .and_then(|(_, sig)| sig.args.get(args.len()));
                let params = if let Some(Fn(s)) = sig {
                    &s.args[..]
                } else {
                    &[]
                };
                self.closure(x, params)
            } else {
                self.expr(x)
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
            args.push((x, actual));
        }
        if let Some((min, sig)) = resolved {
            if let Some(effects) = &sig.effects {
                self.body.effects.extend(effects.iter().cloned())
            } else {
                self.body.uncertain = true
            }
            if spread {
                self.out.emit(
                    n.span(),
                    "Unchecked",
                    "argument count depends on list expansion",
                );
                return sig.ret.subst(&Bindings::new());
            }
            if args.len() < min || args.len() > sig.args.len() {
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
            let mut bindings = Bindings::new();
            for ((_, got), want) in args.iter().zip(&sig.args) {
                want.bind(got, &mut bindings)
            }
            let applied = sig.subst(&bindings);
            for (i, ((node, actual), expected)) in args.iter().zip(&applied.args).enumerate() {
                self.check_arg(
                    *node,
                    expected,
                    actual,
                    &format!("argument {} of {name}", i + 1),
                )
            }
            return applied.ret;
        }
        if unmatched {
            return self.unresolved(n, &args, format!("no rule matches the arguments of {name}"));
        }
        if method {
            return self.unresolved(n, &args[1..], format!("unresolved method {name}"));
        }
        match name {
            "defined" | "exists" | "delete" => {
                if name == "delete" {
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
                self.body.effects.insert("Exn".into());
                Never
            }
            "say" | "print" | "warn" => {
                self.body.effects.insert("IO".into());
                Bool
            }
            "wantarray" => Bool.nullable(),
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
        for (arg, _) in args {
            if let Some(v) = self.env.get_mut(arg.text()) {
                v.current = v.declared.clone().unwrap_or(Unknown)
            }
        }
        self.out.emit(n.span(), "Unchecked", message);
        Unknown
    }
}

//! Last-resort Perl semantics and structural requirements. Reach this
//! point only when source, rules and library contracts had no target.
use super::*;

impl Check<'_> {
    pub(super) fn fallback(
        &mut self,
        call: Call<'_, '_>,
        effect_key: Option<&str>,
        args: Vec<(Expr<'_>, Ty)>,
        spread: bool,
    ) -> Ty {
        let Call {
            site: n,
            name,
            nodes,
            ..
        } = call;
        if call.kind == Kind::Method {
            // UNIVERSAL::VERSION stringifies the version. Without a
            // requirement a package may have no version. An unsatisfied
            // requirement throws before the call can return.
            if name == "VERSION" && !spread && matches!(args.len(), 1 | 2) {
                self.body
                    .tests
                    .version_calls
                    .insert((n.span().start, n.span().end));
                self.unknown_effect();
                if args.len() == 2 {
                    self.observe(n, name, &Effects::label("Exn"));
                    return Str;
                }
                return Str.nullable();
            }
            if name == "can" && args.len() == 2 && !spread {
                // UNIVERSAL::can returns an unbound code reference or undef.
                // Retain the invocant parameter. No purity assumption for an
                // external override, nor a fixed signature for dynamic names.
                self.unknown_effect();
                let target = effect_key
                    .and_then(|k| k.strip_suffix("::can"))
                    .zip(crate::extension::literal(args[1].0))
                    .and_then(|(pkg, method)| self.hierarchy.resolve(&self.idx, pkg, method));
                let loaded = target.is_some()
                    && n.field("invocant").is_some_and(|v| {
                        v.kind() == "bareword"
                            && self.body.tests.required_package.as_deref() == Some(v.text())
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
                if name == "isa"
                    && !spread
                    && let Some(class) = self.class_literal(args[1].0)
                {
                    self.body.tests.isa_tests.insert(n.span().start, class);
                }
                // UNIVERSAL returns a truth value. An override outside this
                // workspace may have effects, so never infer purity here.
                self.unknown_effect();
                return Bool;
            }
            if !spread
                && crate::source::identifier(name)
                && self.demand(n, args[0].0, &args[0].1, Some(name), &args[1..])
            {
                return Unknown;
            }
            return self.unresolved(n, &args[1..], format!("unresolved method {name}"));
        }
        if !spread
            && call.kind == Kind::Callback
            && let Some(site) = n.first()
            && self.demand(n, site, &Unknown, None, &args)
        {
            return Unknown;
        }
        match name {
            "defined" | "exists" | "delete" => {
                if name == "delete" {
                    self.observe(n, name, &Effects::label("State"));
                    if let Some(field) = nodes.first()
                        && let Some(base) = field.first()
                    {
                        self.check_slot_write(*field);
                        let binding = self.element_binding(*field, base);
                        let key = field.field("key");
                        if let Some(name) = key.and_then(crate::extension::literal)
                            && self.record_contracts(&binding).any(|fields| {
                                fields.get(name).is_some_and(|(_, optional)| !optional)
                            })
                        {
                            self.out.emit(
                                field.span(),
                                "TypeMismatch",
                                format!("cannot delete required field {name}"),
                            );
                        }
                        self.write_binding(binding, Store::Delete(key.map(|k| k.text())))
                    }
                    // The operand was read before the write. Deleting an
                    // absent key returns undef, slices have list semantics.
                    match args.as_slice() {
                        [(field, old)]
                            if matches!(
                                field.kind(),
                                "hash_element_expression" | "array_element_expression"
                            ) =>
                        {
                            old.clone().nullable()
                        }
                        _ => Unknown,
                    }
                } else {
                    Bool
                }
            }
            "length" | "int" | "index" | "ord" | "time" => {
                self.body.values.single_results.insert(n.id());
                Int
            }
            "sqrt" | "rand" => Num,
            "uc" | "lc" | "join" | "sprintf" | "ref" => Str,
            "scalar" => args.into_iter().last().map_or(Undef, |(_, v)| v),
            "die" | "exit" => {
                self.body.flow.exits |= name == "exit";
                self.observe(n, name, &Effects::label("Exn"));
                Never
            }
            "say" | "print" | "warn" => {
                // warn can carry an exception object. Print and say consume
                // the list as text, even when a producer returns a reference.
                if name != "warn" {
                    let usage = if name == "say" {
                        index::TextUse::Say
                    } else {
                        index::TextUse::Print
                    };
                    for (site, ty) in &args {
                        self.text_operand(*site, ty, usage);
                    }
                }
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
                    "expected def, impl or where for a declaration",
                );
                self.unknown_effect();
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
    pub(super) fn unresolved(
        &mut self,
        n: Expr<'_>,
        args: &[(Expr<'_>, Ty)],
        message: String,
    ) -> Ty {
        self.unknown_effect();
        self.body.flow.facts = Default::default();
        for (arg, _) in args {
            self.escaped(*arg, false);
        }
        self.out.emit(n.span(), "Unchecked", message);
        Unknown
    }
}

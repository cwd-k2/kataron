//! Select a source declaration, external contract or provider model.
//! Only an open target may fall through to Perl's default semantics.
use super::*;
use crate::stdlib::dispatch::DISPATCH;

#[derive(Default)]
pub(super) enum Target {
    #[default]
    Open,
    Rejected,
    Result(Ty),
    Checked(Signature),
}
// Only an explicit array parameter repeats its element contract.
// Positional reads from @_ describe a prefix, never the remaining values.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tail {
    Fixed,
    Open,
    Positional,
    Repeated,
}
pub(super) struct Signature {
    pub minimum: usize,
    pub tail: Tail,
    pub sig: Sig,
    pub inferred: Option<Box<Ty>>,
}
impl Target {
    pub fn signature(&self) -> Option<&Signature> {
        if let Self::Checked(s) = self {
            Some(s)
        } else {
            None
        }
    }
}

#[derive(Default)]
pub(super) struct Resolution<'a> {
    pub target: Target,
    pub scalar_first: bool,
    pub open_class_result: bool,
    pub method_symbol: Option<usize>,
    pub key: Option<String>,
    pub owner: Option<String>,
    pub interface: Option<&'static api::Contract>,
    pub retry: bool,
    pub recursive: bool,
    pub numeric_result: NumericUse,
    pub annotated: bool,
    pub numeric_context: bool,
    pub parameters: &'a [String],
    pub mutates: BTreeSet<usize>,
    pub demands: Option<&'a index::Demands>,
    pub result_source: Option<&'a index::ResultSource>,
}
impl<'a> Resolution<'a> {
    pub fn is_open(&self) -> bool {
        matches!(self.target, Target::Open) && !self.retry
    }
    pub(super) fn select_member(&mut self, dispatch: Dispatch<'a>, member: dispatch::Member) {
        self.select_source(dispatch.function, member.sig, member.mutates);
        if dispatch.modifier.replaces() {
            // An around callback can discard the underlying result.
            self.result_source = None;
            self.numeric_result = NumericUse::Unknown;
            self.interface = None;
        }
    }
    pub(super) fn select_source(&mut self, f: &'a Function, sig: Sig, writes: BTreeSet<usize>) {
        self.annotated = f.annotated;
        self.numeric_result = f.numeric_result;
        self.numeric_context = !f.annotated && !f.demands.forwards_contract;
        self.mutates = writes;
        self.parameters = &f.parameters;
        self.demands = Some(&f.demands);
        self.result_source = f.result_source.as_ref();
        self.target = Target::Checked(Signature {
            tail: if !f.variadic {
                Tail::Fixed
            } else if !f.annotated && f.parameters.is_empty() {
                Tail::Positional
            } else if f.annotated && f.parameters.last().is_some_and(|p| p.starts_with('@')) {
                Tail::Repeated
            } else {
                Tail::Open
            },
            minimum: f.minimum,
            sig,
            inferred: None,
        });
    }
}

impl<'a> Check<'a> {
    fn call_key(&self, name: &str) -> String {
        self.imports
            .get(name)
            .cloned()
            .unwrap_or_else(|| qualify(&self.pkg, name))
    }

    pub(in crate::check) fn lookup(&self, name: &str) -> Option<&'a Function> {
        let key = self.call_key(name);
        self.lookup_qualified(name, &key)
    }

    fn lookup_qualified(&self, name: &str, key: &str) -> Option<&'a Function> {
        self.idx
            .get(key)
            .or_else(|| self.idx.get(&format!("{}::{name}", self.pkg)))
    }

    pub(in crate::check) fn requires_argument(&self, name: &str) -> bool {
        if self.constant(name).is_some() || self.names.contains_key(name) {
            return false;
        }
        if let Some(f) = self.lookup(name) {
            return f.annotated && f.minimum > 0;
        }
        let key = self.call_key(name);
        crate::stdlib::api::lookup(&key, false).is_some_and(|spec| spec.min > 0)
            || self
                .catalog
                .function(&key)
                .and_then(|c| c.minimum)
                .is_some_and(|n| n > 0)
    }

    // Early questions about context and parameter projection use the same
    // shadowing rules as a normal call. Only resolved calls publish facts.
    fn strong_operator(&self, site: Expr<'_>, name: &str) -> bool {
        site.kind() == "func1op_call_expression"
            && !self.imports.contains_key(name)
            && !crate::stdlib::lookup(name).is_some_and(|b| b.plan.weak)
    }

    pub(in crate::check) fn standard_candidate(
        &self,
        site: Expr<'_>,
    ) -> Option<&'static crate::stdlib::Builtin<'static>> {
        let site = crate::ir::ungroup(site);
        let name = match site.kind() {
            "function" | "bareword" => site.text(),
            "function_call_expression"
            | "ambiguous_function_call_expression"
            | "func0op_call_expression"
            | "func1op_call_expression" => site.get("function"),
            _ => return None,
        };
        let spec = crate::stdlib::candidate(name)?;
        if name.starts_with("CORE::")
            || self.strong_operator(site, name)
            || (!self.imports.contains_key(name)
                && self.lookup(name).is_none()
                && self.constant(name).is_none())
        {
            Some(spec)
        } else {
            None
        }
    }

    pub(super) fn resolve_function(
        &mut self,
        call: Call<'_, '_>,
        plan: &mut Resolution<'a>,
    ) -> Option<Ty> {
        let Call {
            site: n,
            name,
            nodes,
            ..
        } = call;
        let key = self.call_key(name);
        // A same-package method does not override a Perl unary operator.
        // Explicit imports can override builtins, CORE:: always selects Perl.
        let builtin = self.strong_operator(n, name);
        let local = if builtin || n.get("function").starts_with("CORE::") {
            None
        } else {
            self.lookup_qualified(name, &key).or_else(|| {
                if !index::objects::installer(name) {
                    return None;
                }
                self.idx
                    .get(&format!("#install:{}:{}", self.path, n.span().start))
            })
        };
        if let Some(f) = local {
            if let Some(class @ index::Instance::Fixed(_)) = &f.instance {
                self.remember_instance(n, class.clone());
            }
            plan.recursive = self.note_recursion(f);
            plan.select_source(f, f.sig.clone(), f.mutates.clone());
        }
        if let Some(result) = self.named_arguments(n, &key, nodes) {
            return Some(result);
        }
        if local.is_some_and(|f| f.annotated) {
            plan.key = Some(key);
            return None;
        }
        plan.interface = self.catalog.function(&key);
        plan.retry = self.rules.typed_calls(&key);
        plan.key = Some(key);
        if let Err(e) = self.provider_target(call, None, plan) {
            self.out.emit(n.span(), "InvalidDerivation", e);
            return Some(Unknown);
        }
        None
    }

    pub(super) fn note_recursion(&mut self, f: &Function) -> bool {
        let direct = self.body.definition == Some(f.def.span.start) && self.path == f.def.file;
        self.body.recursive |= direct;
        direct
    }

    pub(super) fn resolve_callback(&mut self, n: Expr<'_>) -> Target {
        let Some(var) = n.first() else {
            return Target::Open;
        };
        let callee = self.expr(var);
        let (sig, variadic) = match callee {
            Fn(sig) => {
                let open = sig.implicit_args;
                (*sig, open)
            }
            Var(_) => {
                let Some(sig) = self.given.iter().find_map(|j| match j {
                    crate::types::Judgment::Subtype(left, Fn(sig)) if *left == callee => {
                        Some(*sig.clone())
                    }
                    _ => None,
                }) else {
                    return Target::Open;
                };
                (sig, false)
            }
            _ => return Target::Open,
        };
        Target::Checked(Signature {
            tail: if variadic { Tail::Open } else { Tail::Fixed },
            minimum: if variadic { 0 } else { sig.args.len() },
            sig,
            inferred: None,
        })
    }

    pub(super) fn resolve_method<'s>(
        &mut self,
        call: Call<'_, 's>,
        plan: &mut Resolution<'a>,
        args: &mut Vec<(Expr<'s>, Ty)>,
    ) -> Option<Ty> {
        let Call {
            site: n,
            name,
            nodes,
            ..
        } = call;
        let Some(receiver) = n.field("invocant") else {
            return Some(Unknown);
        };
        let dispatch = if matches!(receiver.text(), "__PACKAGE__" | "__CLASS__") {
            Some(self.pkg.clone())
        } else if receiver.kind() == "bareword" {
            Some(receiver.text().into())
        } else if let Some(arg) = Self::referent(receiver) {
            self.receiver(arg, &Unknown)
        } else {
            None
        };
        let dynamic = self.dynamic_receiver(receiver);
        if let Some(owner) = dispatch.as_deref()
            && let Some(t) = self.named_arguments(receiver, &qualify(owner, name), nodes)
        {
            if dynamic {
                self.remember_instance(n, index::Instance::Invocant);
            }
            return Some(t);
        }
        // Perl parses a known sub in invocant position as a zero-argument
        // call. Resolve imported and qualified spellings through the same key.
        let factory = receiver.kind() == "bareword" && {
            let key = self.call_key(receiver.text());
            let source = self.lookup_qualified(receiver.text(), &key);
            source.is_some_and(|f| {
                f.minimum == 0 && (f.instance.is_some() || matches!(f.sig.ret, Object(_)))
            }) || (self
                .catalog
                .function(&key)
                .is_some_and(api::Contract::factory)
                && !source.is_some_and(|f| f.annotated))
        };
        let recv = if factory {
            self.call(receiver, Some((receiver.text(), &[])))
        } else if receiver.kind() == "bareword" {
            Str
        } else {
            self.expr(receiver)
        };
        let pkg = if factory {
            match self.instance(receiver) {
                Some(index::Instance::Fixed(class)) => Some(class),
                _ => match &recv {
                    Object(class) => Some(class.clone()),
                    _ => None,
                },
            }
        } else {
            self.receiver(receiver, &recv)
        };

        if let Some(cases) = self.union_members(&recv, name) {
            return Some(self.call_union(call, receiver, &recv, cases));
        }
        plan.interface = pkg.as_deref().and_then(|cls| self.api_method(cls, name));
        plan.key = pkg.as_ref().map(|pkg| qualify(pkg, name));
        plan.owner = pkg;
        args.push((receiver, recv));
        let method = self.method_declaration(plan.owner.as_deref(), name)?;
        if nodes.is_empty() && method.reader() {
            self.body.values.single_results.insert(n.id());
        }
        let dispatch = method.dispatch()?;
        let f = dispatch.function;
        if f.annotated {
            plan.interface = None;
        }
        let mut member = self.specialize_member(call, &args[0], dispatch, plan.owner.as_deref());
        // A virtual call may reach an override of a throwing
        // base implementation. Only a contract or a direct
        // dispatch can establish that control never returns.
        if member.sig.ret == Never
            && !f.annotated
            && DISPATCH.parent_method(name).is_none()
            && !plan.interface.is_some_and(api::Contract::throws)
            && (factory
                || receiver.kind() != "bareword" && crate::extension::literal(receiver).is_none())
        {
            member.sig.ret = Unknown;
            member.sig.effects = None;
        }
        plan.open_class_result = !factory
            && receiver.kind() == "bareword"
            && plan.owner.as_deref() == Some(receiver.text())
            && crate::source::identifier(name)
            && !f.annotated
            && f.sig.ret == Unknown
            && member.instance.is_none()
            && plan.interface.is_none();
        if let Some(key) = n.field("method") {
            plan.method_symbol = Some(self.out.symbols.len());
            self.symbol(key, Fn(Box::new(member.sig.clone())), f.def.clone(), false)
        }
        if let Some(class) = member.instance.take() {
            self.remember_instance(n, class);
        }
        plan.recursive = self.note_recursion(f);
        plan.select_member(dispatch, member);
        None
    }

    fn method_declaration(
        &self,
        owner: Option<&str>,
        name: &str,
    ) -> Option<index::hierarchy::Method<'a>> {
        let class = if DISPATCH.parent_method(name).is_some() {
            &self.pkg
        } else {
            owner?
        };
        if name == DISPATCH.next && !self.body.routine.is_empty() && class == self.pkg {
            return self.hierarchy.next(&self.idx, class, &self.body.routine);
        }
        self.hierarchy.lookup(&self.idx, class, name)
    }
}

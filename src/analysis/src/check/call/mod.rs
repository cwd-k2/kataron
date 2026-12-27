//! Calls evaluate the receiver first and each argument once. Rules can
//! refine the selected signature after contextual callback typing.
pub(super) mod api;
mod append;
mod apply;
mod arguments;
pub(super) mod builtins;
mod demands;
mod dispatch;
pub(super) mod external;
mod fallback;
mod interpolation;
mod library;
mod locations;
mod named;
mod projection;
mod prototypes;
mod provider;
mod records;
mod removal;
mod resolve;
mod special;
mod standard;
mod template;
mod union;
use super::*;
use crate::{
    index::{Function, hierarchy::Dispatch},
    types::Sig,
};
use arguments::Positions;
use resolve::{Resolution, Signature, Tail, Target};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Function,
    Method,
    Callback,
}

#[derive(Clone, Copy)]
struct Call<'a, 's> {
    site: Expr<'s>,
    name: &'a str,
    nodes: &'a [Expr<'s>],
    kind: Kind,
}
impl Call<'_, '_> {
    // Library models and provider observations exclude the receiver.
    fn explicit<'a, 's>(&self, args: &'a [(Expr<'s>, Ty)]) -> &'a [(Expr<'s>, Ty)] {
        &args[usize::from(self.kind == Kind::Method)..]
    }
}

impl Check<'_> {
    pub(super) fn call<'s>(&mut self, n: Expr<'s>, direct: Option<(&str, &[Expr<'s>])>) -> Ty {
        let kind = match n.kind() {
            "method_call_expression" => Kind::Method,
            "coderef_call_expression" => Kind::Callback,
            _ => Kind::Function,
        };
        let method = kind == Kind::Method;
        let name = direct.map_or_else(
            || n.get(if method { "method" } else { "function" }),
            |(name, _)| name,
        );
        let core = kind == Kind::Function && name.starts_with("CORE::");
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

        let parsed;
        let nodes = if let Some((_, args)) = direct {
            args
        } else {
            parsed = n.field("arguments").map_or_else(Vec::new, Expr::list);
            &parsed
        };
        let nodes = if self.unary_sites.contains(&n.id()) {
            &nodes[..1]
        } else {
            nodes
        };
        let expanded = self.expand_unary_tail(nodes);
        let nodes = expanded.as_deref().unwrap_or(nodes);
        let call = Call {
            site: n,
            name,
            nodes,
            kind,
        };
        let result = if core {
            // Explicit CORE calls bypass imports, source overrides and project providers.
            self.builtin(n, name, nodes, true).unwrap_or_else(|| {
                for &arg in nodes {
                    self.list_value(arg);
                }
                self.unresolved(n, &[], format!("unresolved call to CORE::{name}"))
            })
        } else if !method && let Some(t) = self.special_form(call) {
            t
        } else {
            self.check_call(call, direct.is_some())
        };
        // Arguments still see the pre-call state. A call can subsequently
        // change ambient storage without a lexical argument alias.
        if !matches!(
            self.standard_input(n),
            Some(crate::stdlib::Evaluation::Sentinel(_))
        ) {
            self.body.flow.facts.cache = None;
        }
        self.body.flow.facts.ambient.clear();
        result
    }

    fn check_call(&mut self, call: Call<'_, '_>, direct: bool) -> Ty {
        let Call {
            site: n,
            name,
            nodes,
            kind,
        } = call;
        let mut args = vec![];
        let mut plan = Resolution::default();
        match kind {
            Kind::Method => {
                if let Some(result) = self.resolve_method(call, &mut plan, &mut args) {
                    return result;
                }
            }
            Kind::Callback => plan.target = self.resolve_callback(n),
            Kind::Function => {
                if let Some(result) = self.resolve_function(call, &mut plan) {
                    return result;
                }
            }
        }
        if plan.is_open()
            && kind == Kind::Function
            && let Some(operation) = plan
                .key
                .as_deref()
                .and_then(|key| self.catalog.topic_block(key))
            && let Some(block) = n.child("indirect_object").and_then(|v| v.child("block"))
        {
            return self.topic_callback(n, block, nodes, operation);
        }
        // Qualified library declarations use the resolved key, including
        // imported aliases. A workspace declaration or provider wins.
        if kind == Kind::Function
            && let Some(spec) = plan.key.as_deref().and_then(crate::stdlib::module)
        {
            let standard = plan.is_open() && plan.interface.is_none();
            // A matching .pt declaration can also be open in the workspace.
            // Preserve callback context without replacing a source signature.
            if let Some((position, class)) = spec.plan.callback_inputs
                && (standard
                    || plan.annotated && plan.target.signature().is_some_and(|s| s.sig == spec.sig))
            {
                self.uniform_inputs(position, class, nodes);
            }
            if standard {
                return self.standard_call(n, spec, nodes);
            }
        }
        if direct && plan.is_open() {
            if kind == Kind::Function
                && plan.interface.is_none()
                && !self.imports.contains_key(name)
                && let Some(t) = self.builtin(n, name, nodes, false)
            {
                return t;
            }
            if let Some(t) = self.assumed_call(n, name, nodes) {
                return t;
            }
        }
        if let Some(owner) = plan.owner.as_deref() {
            self.listener_inputs(owner, name, nodes);
        }
        // A method or a source override does not inherit a Perl prototype.
        plan.scalar_first = kind == Kind::Function
            && plan
                .key
                .as_deref()
                .is_some_and(|key| self.scalar_input(key).is_some());
        let Some(positions) =
            self.arguments(nodes, plan.target.signature(), plan.scalar_first, &mut args)
        else {
            return Never;
        };
        if kind == Kind::Callback
            && let Some(site) = n.first()
        {
            self.invoke_callback(site);
        }
        for (arg, ty) in &args {
            if matches!(ty, Fn(_)) {
                self.invoke_callback(*arg);
            }
        }

        if let Err(error) = self.refine_call(call, &mut plan, &args) {
            self.out.emit(n.span(), "InvalidDerivation", error);
            return Unknown;
        }
        if matches!(positions, Positions::Exact) {
            if plan.numeric_result != NumericUse::Unknown {
                self.body
                    .tests
                    .numeric_calls
                    .insert((n.span().start, n.span().end), plan.numeric_result);
            }
            self.specialize_result(call, &mut plan, &args);
            self.specialize_record(call, &mut plan, &args);
            if plan.open_class_result
                && !plan.recursive
                && let (Some(class), Target::Checked(target)) = (&plan.owner, &mut plan.target)
                && target.sig.ret == Unknown
            {
                // Fill only the result slot. Preserve the source signature,
                // effects, argument checks and navigation target.
                match self
                    .rules
                    .class_result(class, name, call.explicit(&args).len(), self.names)
                {
                    Ok(Some(value)) => target.sig.ret = value,
                    Ok(None) => {}
                    Err(error) => self.out.emit(n.span(), "InvalidDerivation", error),
                }
            }
            if let Target::Checked(target) = &mut plan.target
                && target.sig.ret == Unknown
                && let Some(spec) = plan.interface
            {
                let params = call.explicit(&args);
                if spec.accepts_count(params.len()) {
                    target.sig.ret = spec.value(
                        plan.owner.as_deref(),
                        params.len(),
                        params.first().map(|p| p.1.clone()),
                    );
                }
            }
        }
        if kind == Kind::Function {
            self.publish_call(call, &plan.target, &args);
        } else if let (Some(i), Target::Checked(target)) = (plan.method_symbol, &plan.target)
            && let Fn(sig) = &mut self.out.symbols[i].ty
        {
            sig.ret.clone_from(&target.sig.ret);
        }
        self.finish_call(call, plan, args, positions)
    }

    fn finish_call(
        &mut self,
        call: Call<'_, '_>,
        plan: Resolution<'_>,
        args: Vec<(Expr<'_>, Ty)>,
        positions: Positions,
    ) -> Ty {
        let spread = matches!(positions, Positions::Spread { .. });
        let Call {
            site: n,
            name,
            nodes,
            kind,
        } = call;
        let read = if plan.annotated && !spread {
            self.read_position(call, &plan, &args)
        } else {
            None
        };
        let open = spread
            || self.body.params.open
                && nodes
                    .iter()
                    .skip(usize::from(plan.scalar_first))
                    .copied()
                    .any(crate::ir::is_arguments);
        let explicit = call.explicit(&args);
        if matches!(plan.target, Target::Open)
            && let Some(model) = plan
                .key
                .as_deref()
                .and_then(|key| self.catalog.model(key, kind == Kind::Method))
        {
            return self.library_call(n, model, explicit, open);
        }
        if let Some(spec) = plan.interface {
            let has_signature = matches!(plan.target, Target::Checked(_));
            if let Some(t) = self.interface_result(
                n,
                spec,
                explicit,
                plan.owner.as_deref(),
                has_signature,
                open,
            ) {
                return t;
            }
        }
        match plan.target {
            Target::Open => self.fallback(call, plan.key.as_deref(), args, spread),
            Target::Rejected => {
                self.unresolved(n, &args, format!("no rule matches the arguments of {name}"))
            }
            Target::Result(t) => {
                self.unknown_effect();
                t
            }
            Target::Checked(mut target) => {
                let prefix = &args[..positions.prefix(args.len())];
                if !spread
                    && plan.numeric_context
                    && let Some(class) = plan.owner.as_deref()
                {
                    self.apply_postconditions(n, class, name, &args, &mut target.sig.ret);
                }
                if let Some(req) = plan.demands {
                    if !spread && !plan.recursive {
                        for &(slot, usage) in &req.text {
                            if let Some((arg, ty)) = arguments::stable_argument(call, &args, slot) {
                                self.text_operand(*arg, ty, usage);
                            }
                        }
                    }
                    self.check_demands(n, req, prefix, positions, plan.recursive);
                }
                let result = self.apply_call(
                    n,
                    name,
                    target,
                    apply::Application {
                        numeric_context: plan.numeric_context,
                        read,
                        args,
                        parameters: plan.parameters,
                        mutates: plan.mutates,
                        positions,
                    },
                );
                if plan.annotated && matches!(result, Record(_)) && !result.uncertain() {
                    self.body.values.record_results.insert(n.id());
                }
                result
            }
        }
    }
}

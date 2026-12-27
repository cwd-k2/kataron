//! Inference for one named body. The enclosing statement walk owns
//! publication, including the duplicate-definition check.
use super::*;
use crate::index::Function;

impl Function {
    // Fixed scalar suffixes are representable in an inferred function
    // type. Captured inputs are still checked at the underlying call.
    pub(super) fn forwarded_inputs(&self, prefix: usize) -> Option<&[Ty]> {
        let suffix = self.sig.args.get(prefix..)?;
        ((self.annotated || self.demands.forwards_contract)
            && !self.variadic
            && self.minimum == self.sig.args.len()
            && !suffix.is_empty()
            && self.sig.vars.is_empty()
            && self.sig.requires.is_empty()
            && self.mutates.iter().all(|i| *i < prefix)
            && suffix
                .iter()
                .all(|v| matches!(v, Str | Int | Num | Bool | Unknown)))
        .then_some(suffix)
    }

    /// Inferred arguments are used to bind the next pass. Result metadata
    /// is output only, except for widening and receiver classification.
    pub(crate) fn changes_body_input(&self, old: &Self) -> bool {
        self.sig.args != old.sig.args
            || self.minimum != old.minimum
            || self.variadic != old.variadic
            || self.demands.forwards_contract != old.demands.forwards_contract
            || self.widened != old.widened
            || matches!(self.sig.ret, Object(_) | Generic(..))
                != matches!(old.sig.ret, Object(_) | Generic(..))
    }
}

impl Check<'_> {
    pub(super) fn routine(
        &mut self,
        n: Expr<'_>,
        name: Expr<'_>,
        block: Expr<'_>,
        id: &str,
        f: &mut Function,
        siblings: Option<&flow::nested::Entries>,
    ) {
        let env = self.env.clone();
        if let Some(input) = siblings.and_then(|entries| entries.get(name.text())) {
            flow::nested::enter(&mut self.env, input);
        }
        self.prepare_captures(siblings.is_some());
        let outer = std::mem::take(&mut self.body);
        let assumptions = std::mem::replace(&mut self.given, f.sig.requires.clone());
        self.body.definition = Some(name.span().start);
        self.body.native_method = n.native_method();
        self.body.late_result = n.returns_receiver();
        let infer_result = !f.annotated || n.header().is_some_and(|h| h.result.is_none());
        // A paired interface is checked after the body has split the
        // wantarray branches. No single expected type applies to both.
        let contextual = !infer_result && matches!(f.sig.ret, Context(..));
        self.body.result.contextual = contextual;
        if !infer_result && !contextual {
            self.body.result.expected = Some(f.sig.ret.clone());
        }

        let params = index::params(n);
        // At index time imports and possible overrides are still unknown.
        // Complete a fresh-reference projection once the lexical scope exists.
        if infer_result
            && f.sig.ret == Unknown
            && (f.sig.args.contains(&Unknown) || f.sig.args.is_empty())
        {
            let inferred = index::infer::projection(n, &params, |site| {
                self.standard_candidate(site)
                    .is_some_and(|s| s.plan.inputs.instance == Some(0))
            });
            if f.sig.args.is_empty() && !f.annotated && !inferred.vars.is_empty() {
                f.sig.args = inferred.args;
                f.sig.vars = inferred.vars;
            } else {
                index::infer::generalize_inputs(&mut f.sig, inferred);
            }
        }
        // Only an entire body forwarding untouched @_ preserves input
        // coordinates. Never append or recursively embed a second summary.
        let relay = if !f.annotated && n.child("signature").is_none() {
            let target = self
                .program
                .forwarding_call(block)
                .filter(|(_, offset)| *offset == 0)
                .and_then(|(name, _)| self.lookup(name))
                .filter(|t| t.def != f.def);
            self.forward_inputs(target, f);
            target
        } else {
            None
        };
        self.bind_parameters(n, name, f, &params);
        // A partial signature still has open inputs. Keep the provenance
        // and call requirements of those slots when others are annotated.
        if !f.annotated || !self.body.params.positions.is_empty() {
            self.body.routine = name.text().to_owned();
        }
        for g in &self.given {
            if let crate::types::Judgment::Condition(s) = g {
                for p in s.split("&&") {
                    self.body.flow.facts.add(p, true)
                }
            }
        }

        let tail = self.block(block, true);
        self.summarize_inputs(f, name);
        if f.mutates.is_empty() && f.sig.vars.is_empty() {
            f.demands.record = self.record_reads(n, block, &params).map(Box::new);
        }
        if contextual {
            let actual = self.body.result.join_tail(tail);
            self.check_context_result(name, &f.sig.ret, actual);
        } else if infer_result {
            index::infer::result_bound(f, self.body.result.join_tail(tail), self.body.recursive);
        }
        if infer_result && f.sig.ret == Unknown && !f.widened && !self.body.result.has_scalar_exit()
        {
            f.result_source = self
                .body
                .result
                .path
                .take()
                .filter(|p| !f.mutates.contains(&p.input))
                .map(index::ResultSource::Path)
                .or_else(|| {
                    index::infer::named_constructor(n, |site| {
                        self.standard_plan(site)
                            .is_some_and(|p| p.inputs.instance == Some(0))
                    })
                });
        } else if infer_result
            && !f.annotated
            && !self.body.recursive
            && matches!(f.sig.ret, Context(..))
            && !self.body.result.has_scalar_exit()
        {
            f.result_source = self
                .body
                .result
                .list
                .take()
                .map(index::ResultSource::List)
                .or_else(|| {
                    relay
                        .filter(|t| t.sig.ret == f.sig.ret)?
                        .result_source
                        .as_ref()
                        .filter(|s| matches!(s, index::ResultSource::List(_)))
                        .cloned()
                });
        } else if infer_result
            && !f.annotated
            && !self.body.recursive
            && matches!(&f.sig.ret, Union(xs) if xs.contains(&Undef))
            && !self.body.result.has_scalar_exit()
        {
            f.result_source = self
                .defined_input(n, block)
                .map(index::ResultSource::DefinedIf);
        } else {
            f.result_source = None;
        }
        if let Some(path) = &f.result_source {
            self.out
                .result_paths
                .insert(name.span().start, path.label());
        }
        f.numeric_result = if !f.annotated && matches!(f.sig.ret, Str | Union(_)) {
            self.body.result.numeric
        } else {
            NumericUse::Unknown
        };
        let bound = f.sig.effects.as_ref().filter(|_| f.explicit_effects);
        self.check_effects(name, id, bound);
        if !f.explicit_effects {
            f.sig.effects = std::mem::take(&mut self.body.effects).inferred();
        }
        self.symbol(name, Fn(Box::new(f.sig.clone())), f.def.clone(), true);

        self.given = assumptions;
        self.body = outer;
        self.env = env;
    }

    // A single direct call with the untouched @_ has exactly the callee's
    // input obligations. Keep its effects, return and evidence independent.
    fn forward_inputs(&mut self, target: Option<&Function>, f: &mut Function) {
        if f.demands.forwards_contract {
            f.sig.args.clear();
            f.variadic = true;
            f.minimum = 0;
        }
        let Some(target) = target else {
            return;
        };
        let Some(args) = target.forwarded_inputs(0) else {
            return;
        };
        f.sig.args = args.to_vec();
        f.variadic = false;
        f.minimum = target.minimum;
        self.body.params.demands.forwards_contract = true;
    }

    fn prepare_captures(&mut self, nested: bool) {
        // Sibling subs share the pad. An initially empty hash
        // is not permanently empty once a sibling writes it.
        for slot in self.env.values_mut() {
            if matches!(&slot.current, Hash(t) if **t == Never)
                && let Some(t) = self
                    .out
                    .hash_writes
                    .get(&slot.def.start)
                    .filter(|t| **t != Never)
            {
                slot.current = Hash(Box::new(t.clone()));
            } else if nested && !self.out.storage.contains_key(&slot.def.start) {
                // Sibling entry points can run after a later
                // initializer has populated a shared collection.
                match &slot.current {
                    Hash(t) if **t == Never => slot.current = Hash(Box::new(Unknown)),
                    Array(t) if **t == Never => slot.current = Unknown.array(),
                    Tuple(items) if items.is_empty() => slot.current = Unknown.array(),
                    _ => (),
                }
            }
        }
    }

    fn bind_parameters(&mut self, n: Expr<'_>, name: Expr<'_>, f: &Function, params: &[Expr<'_>]) {
        if f.def.file != self.path
            && n.child("signature").is_none()
            && crate::source::is_interface(&f.def.file)
        {
            // A plain Perl body consumes the declared arguments through @_.
            // An interface rest parameter describes zero or more slots.
            // An inferred open prefix has no declared element bound.
            let setup = crate::ir::ParameterSetup::read(n);
            self.body.params.entry_branch = n.field("body").and_then(|block| {
                let node = *self
                    .program
                    .instruction(block)
                    .inputs
                    .get(setup.statements)?;
                let inst = self.program.instruction(node);
                let branch = match (inst.op, inst.inputs.as_slice()) {
                    (Op::Return, [value]) => crate::ir::ungroup(*value),
                    _ => node,
                };
                Some(branch.id())
            });
            let vars = setup.vars;
            self.body.params.invocant = vars.first().map(|v| v.span().start);
            for (i, v) in vars.iter().enumerate() {
                self.body.params.declared_inputs.insert(v.span().start, i);
            }
            self.bind_arguments(name, &f.sig.args);
            if f.minimum < f.sig.args.len() {
                let (rest, prefix) = if f.variadic {
                    f.sig.args.split_last().unwrap()
                } else {
                    (&Never, f.sig.args.as_slice())
                };
                self.env
                    .get_mut(&Binding::Named("@_".into()))
                    .unwrap()
                    .set_arguments(prefix, rest, f.minimum);
            }
        }
        if n.child("signature").is_none() && !f.annotated {
            self.body.params.classes = self.input_classes(name.text());
            self.body.params.open = true;
            let setup = crate::ir::ParameterSetup::read(n);
            let vars = setup.vars;
            self.body.params.tail = setup.tail.map(|var| (var.span().start, vars.len()));
            self.body.params.invocant = vars.first().map(|v| v.span().start);
            for (i, v) in vars.iter().enumerate() {
                self.body.params.positions.insert(v.span().start, i);
            }
            if !f.sig.args.is_empty() {
                let mut inputs = f.sig.args.clone();
                for (ty, class) in inputs.iter_mut().zip(self.body.params.classes) {
                    if *ty == Unknown && !class.is_empty() {
                        *ty = Object(class.clone())
                    }
                }
                self.bind_arguments(name, &inputs);
            }
        }
        // Native method signatures omit the receiver in Perl, but dispatch
        // and mutation summaries use the full argument list.
        for (i, param) in params.iter().enumerate() {
            let i = i + usize::from(n.native_method());
            if let Some(var) = param.child("scalar") {
                let ty = f.sig.args.get(i).cloned().unwrap_or(Unknown);
                if i == 0 {
                    self.body.params.invocant = Some(var.span().start);
                }
                if ty == Unknown && param.field("default").is_none() {
                    self.body.params.positions.insert(var.span().start, i);
                } else {
                    self.body.params.declared_inputs.insert(var.span().start, i);
                }
                if let Some(default) = param.field("default") {
                    let actual = self.expr(default);
                    self.check_arg(default, &ty, &actual, "default argument")
                }
                self.define(var, Some(ty.clone()), ty);
            } else if let Some(var) = param.child("array")
                && let Some(elem) = f.sig.args.get(i).filter(|t| **t != Unknown)
            {
                let array = elem.clone().array();
                self.define(var, Some(array.clone()), array);
            }
        }
    }

    fn summarize_inputs(&mut self, f: &mut Function, name: Expr<'_>) {
        f.mutates = self
            .body
            .flow
            .writes
            .iter()
            .filter_map(|id| self.body.params.input_position(id))
            .collect();
        if self.body.native_method
            && (!self.body.flow.stores.is_disjoint(&self.field_sites)
                || !self.body.flow.writes.is_disjoint(&self.field_sites))
        {
            f.mutates.insert(0);
            self.observe(name, "field write", &Effects::label("State"));
        }
        for (&i, ty) in &self.body.params.constraints {
            if let Some(arg) = f.sig.args.get_mut(i) {
                *arg = if *ty == Num && self.body.params.text_cases.contains(&i) {
                    Num.join(Str)
                } else {
                    ty.clone()
                }
            }
        }
        f.demands = std::mem::take(&mut self.body.params.demands);
        for input in &f.demands.interpolation {
            self.out
                .requirements
                .entry(name.span().start)
                .or_default()
                .insert(format!("arg {}: Interpolated", input + 1));
        }
        for d in &f.demands.calls {
            self.out
                .requirements
                .entry(name.span().start)
                .or_default()
                .insert(format!("arg {}: {}", d.source.input + 1, d.label()));
        }
        if !matches!(f.sig.ret, Object(_) | Generic(..)) {
            f.instance = self.body.result.class.take();
        }
    }
}

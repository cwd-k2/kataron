//! Execute a compiled standard contract after normal name resolution.
//! Only the selected evaluation strategy visits operands. In particular a
//! writable location must not first be flattened as an ordinary Perl list.
mod edit;
mod observations;
mod pairs;
mod steps;
use super::*;
use crate::stdlib::{self, Builtin, Evaluation as Eval};
use steps::Frame;

impl Check<'_> {
    pub(in crate::check) fn standard_plan(
        &self,
        site: Expr<'_>,
    ) -> Option<&'static stdlib::Plan<'static>> {
        self.body.tests.standard.get(&site.id()).copied()
    }

    pub(in crate::check) fn standard_fact(&self, site: Expr<'_>) -> Option<stdlib::Fact> {
        self.standard_plan(site)?.fact
    }

    pub(in crate::check) fn standard_input(&self, site: Expr<'_>) -> Option<Eval<'static>> {
        self.standard_plan(site).map(|plan| plan.eval)
    }

    pub(in crate::check) fn partition<'s>(
        &self,
        site: Expr<'s>,
    ) -> Option<(&'static stdlib::Partition<'static>, Expr<'s>, Expr<'s>)> {
        let parts = self.standard_plan(site)?.partition.as_ref()?;
        let args = site.field("arguments")?.list();
        Some((parts, *args.get(parts.pattern)?, *args.get(parts.source)?))
    }

    pub(super) fn builtin(
        &mut self,
        site: Expr<'_>,
        name: &str,
        args: &[Expr<'_>],
        core: bool,
    ) -> Option<Ty> {
        let spec = stdlib::lookup(name)?;
        if spec.plan.core_only && !core {
            self.out.emit(
                site.span(),
                "Syntax",
                format!("use CORE::{name} to call the Perl builtin"),
            );
            for &arg in args {
                if self.list_value(arg) == Never {
                    return Some(Never);
                }
            }
            return Some(Unknown);
        }
        Some(self.standard_call(site, spec, args))
    }

    pub(super) fn standard_call(
        &mut self,
        site: Expr<'_>,
        spec: &'static Builtin<'static>,
        args: &[Expr<'_>],
    ) -> Ty {
        // Loop analysis may visit this site with weaker facts.
        self.body.tests.success_lists.remove(&site.id());
        self.body.tests.cache_tests.remove(&site.id());
        self.body.tests.byte_bounds.remove(&site.id());
        self.body.tests.standard.insert(site.id(), &spec.plan);
        let result = self.standard_result(site, spec, args);
        if !matches!(result, Context(..) | Tuple(_) | Unknown | Never | Void) {
            self.body.values.single_results.insert(site.id());
        }
        result
    }

    pub(in crate::check) fn standard_effects(
        &mut self,
        site: Expr<'_>,
        spec: &Builtin<'static>,
        args: &[Expr<'_>],
    ) {
        self.body.flow.exits |= spec.plan.terminate;
        if let Some(guard) = &spec.plan.declared_when
            && !self.effect_applies(site, args, guard)
        {
            return;
        }
        match &spec.sig.effects {
            None => self.unknown_effect(),
            Some(row) if !row.is_empty() => self.observe(site, spec.name, row),
            _ => {}
        }
    }

    fn standard_result(
        &mut self,
        site: Expr<'_>,
        spec: &Builtin<'static>,
        args: &[Expr<'_>],
    ) -> Ty {
        let name = spec.name;
        let plan = &spec.plan;
        let count = args.len();
        let expands =
            plan.eval == Eval::Arguments && args.iter().any(|&arg| lists::spread_node(arg));
        if !expands && (count < spec.min || spec.max.is_some_and(|m| count > m)) {
            let expected = match spec.max {
                None => format!("at least {}", spec.min),
                Some(m) if m == spec.min => m.to_string(),
                Some(m) => format!("{}..{m}", spec.min),
            };
            self.out.emit(
                site.span(),
                "ArityMismatch",
                format!("{name} expects {expected} arguments, got {count}"),
            );
            for &arg in args {
                if self.list_value(arg) == Never {
                    return Never;
                }
            }
            return Unknown;
        }
        let Some(result) = self.evaluate_inputs(site, spec, args) else {
            return Never;
        };
        self.standard_effects(site, spec, args);
        result
    }

    // None means an operand did not return. Some(Never) means the call
    // itself was reached and its own effects must be observed.
    fn evaluate_inputs(
        &mut self,
        site: Expr<'_>,
        spec: &Builtin<'static>,
        args: &[Expr<'_>],
    ) -> Option<Ty> {
        let plan = &spec.plan;
        let name = spec.name;
        let mut result = spec.sig.ret.clone();
        let mut frame = Frame::default();
        match plan.eval {
            Eval::Arguments if plan.pairs.is_some() => {
                let format = plan.pairs.as_ref().unwrap();
                let mut values = Vec::new();
                let positions = self.arguments(args, None, false, &mut values)?;
                let writes = if matches!(positions, Positions::Exact) {
                    pairs::writes(format, &values)
                } else {
                    Err("pairs depend on list expansion")
                };
                match writes {
                    Ok(writes) => {
                        for (var, ty) in writes {
                            self.mutate_slot(
                                var,
                                self.program.binding(var),
                                Mutation::Possible(ty),
                                name,
                            );
                        }
                    }
                    Err(reason) => result = self.unresolved(site, &values, reason.into()),
                }
            }
            Eval::TextList => {
                if let Some(handle) = site.child("indirect_object").and_then(Expr::first)
                    && handle.kind() != "filehandle"
                    && self.scalar(handle) == Never
                {
                    return None;
                }
                let mut values = Vec::new();
                self.arguments(args, None, false, &mut values)?;
                let usage = index::TextUse::Builtin(name);
                if args.is_empty() || matches!(args, [arg] if arg.kind() == "filehandle") {
                    let topic = self.incoming(&Binding::Named("$_".into()));
                    self.text_operand(site, &topic, usage);
                }
                for (arg, ty) in values {
                    self.text_operand(arg, &ty, usage);
                }
            }
            Eval::Label => {
                if let Some(&arg) = args.first()
                    && arg.kind() != "bareword"
                    && self.scalar(arg) == Never
                {
                    return None;
                }
            }
            Eval::Location(op) => result = self.location_value(args[0], name, op),
            Eval::Insert { combine, .. } => self.append(site, name, combine, args)?,
            Eval::Remove(removal) => {
                result = self.remove_item(site, args.first().copied(), removal)
            }
            Eval::Array(function) => {
                let list = self.edit_array(site, args, name, function)?;
                if list == Unknown {
                    return Some(Unknown);
                }
                frame.list = Some(list);
            }
            Eval::Delete(op) => result = self.delete_slot(args, op),
            Eval::Container => {
                (frame.key, frame.value) = self.iteration_types(args[0]);
                if frame.key == Never {
                    return None;
                }
            }
            Eval::Sentinel(token) => {
                frame.reuse = matches!(args,[v] if v.kind()=="bareword" && v.text()==token);
                if !frame.reuse
                    && let Some(&v) = args.first()
                {
                    frame.first = Some(self.scalar(v));
                }
            }
            Eval::Inputs { list } => {
                result = self.evaluate_locations(site, spec, args, list)?;
            }
            Eval::EditText => self.edit_text(site, args)?,
            Eval::Operand { slot: true } if matches!(args,[arg] if arg.kind()=="hash_element_expression") => {
                if self.probe_element(args[0]) == Never {
                    return None;
                }
            }
            Eval::List => {
                let list = self.sequence(args.to_vec());
                if list == Never {
                    return None;
                }
                frame.list = Some(list);
            }
            Eval::Arguments | Eval::Operand { .. } => {
                for (i, &arg) in args.iter().enumerate() {
                    let actual = if spec.max.is_some() || plan.text.is_some() {
                        self.scalar(arg)
                    } else {
                        self.list_value(arg)
                    };
                    if actual == Never {
                        return None;
                    }
                    if plan.text == Some(i) {
                        self.text_operand(arg, &actual, index::TextUse::Builtin(name));
                    }
                    if let Some(want) = spec.sig.args.get(i)
                        && !matches!(want, Unknown | Any)
                    {
                        want.bind(&actual, &mut frame.bindings);
                        self.check_arg(arg, &want.subst(&frame.bindings), &actual, name);
                    }
                    if i == 0 {
                        frame.first = Some(actual);
                    }
                }
            }
        }
        if frame.first == Some(Never) {
            return None;
        }
        if result == Never && spec.sig.ret != Never {
            return None;
        }
        self.apply_steps(site, args, spec, result, frame)
    }

    // Aggregate lvalues yield references. Taking a code reference does not
    // call the referenced function or contribute its body effects.
    fn location_value(
        &mut self,
        arg: Expr<'_>,
        name: &str,
        op: &crate::types::reduction::Function,
    ) -> Ty {
        match arg.kind() {
            "array" | "array_deref_expression" => match self.array_type(arg) {
                t @ Tuple(_) => self.transform(arg, op, t),
                t => t,
            },
            "hash" | "hash_deref_expression" => {
                let base = aggregate_base(arg);
                if base.id() == arg.id() {
                    self.read(arg)
                } else {
                    self.scalar(base)
                }
            }
            "function_call_expression"
                if arg.get("function").starts_with('&') && arg.field("arguments").is_none() =>
            {
                let function = arg.get("function").trim_start_matches('&');
                self.lookup(function)
                    .map_or_else(Ty::open_code, |f| Fn(Box::new(f.sig.clone())))
            }
            "scalar"
            | "array_element_expression"
            | "hash_element_expression"
            | "variable_declaration"
            | "scalar_deref_expression" => self.scalar(arg),
            _ => {
                let t = self.scalar(arg);
                if t == Never {
                    return Never;
                }
                self.out.emit(
                    arg.span(),
                    "TypeMismatch",
                    format!("{name} requires a variable or subroutine"),
                );
                Unknown
            }
        }
    }
}

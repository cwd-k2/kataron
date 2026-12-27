//! Execute a compiled standard contract after normal name resolution.
//! Only the selected evaluation strategy visits operands. In particular a
//! writable location must not first be flattened as an ordinary Perl list.
use super::*;
use crate::stdlib::{self, Builtin, Evaluation as Eval};

impl Check<'_> {
    pub(super) fn builtin(&mut self, site: Expr<'_>, name: &str, args: &[Expr<'_>]) -> Option<Ty> {
        let spec = stdlib::lookup(name)?;
        if matches!(
            spec.eval,
            Eval::Probe { .. }
                | Eval::Open(..)
                | Eval::ReferenceKind
                | Eval::Stat(_)
                | Eval::FileTest
        ) {
            self.body.tests.standard.insert(site.id(), spec.eval);
        }
        let result = self.standard_result(site, spec, args);
        if result == Never && spec.sig.ret != Never {
            return Some(Never);
        }
        self.standard_effects(site, spec, args);
        if !matches!(result, Context(..) | Tuple(_) | Unknown | Never | Void) {
            self.body.values.single_results.insert(site.id());
        }
        Some(result)
    }

    pub(in crate::check) fn standard_effects(
        &mut self,
        site: Expr<'_>,
        spec: &Builtin,
        args: &[Expr<'_>],
    ) {
        // Consuming the private argument array and constructing a fresh
        // value cannot mutate caller-owned storage.
        if spec.local_args
            && site.inside_subroutine()
            && (args.is_empty() || args.first().is_some_and(|&v| crate::ir::is_arguments(v)))
        {
            return;
        }
        if spec.local_fresh
            && args.first().is_some_and(|&v| {
                matches!(
                    crate::ir::ungroup(v).without_hashref_plus().kind(),
                    "anonymous_hash_expression" | "anonymous_array_expression"
                )
            })
        {
            return;
        }
        self.body.flow.exits |= spec.terminate;
        match &spec.sig.effects {
            None => self.unknown_effect(),
            Some(row) if !row.is_empty() => self.observe(site, spec.name, row),
            _ => {}
        }
        if args.is_empty()
            && let Some(row) = &spec.empty_effect
        {
            self.observe(site, spec.name, row);
        }
    }

    fn standard_result(&mut self, site: Expr<'_>, spec: &Builtin, args: &[Expr<'_>]) -> Ty {
        let name = spec.name;
        let mut result = spec.sig.ret.clone();
        let count = args.len();
        let expands =
            spec.eval == Eval::Arguments && args.iter().any(|&arg| lists::spread_node(arg));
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
                self.list_value(arg);
            }
            return Unknown;
        }
        match spec.eval {
            Eval::TextList => {
                if let Some(handle) = site.child("indirect_object").and_then(Expr::first)
                    && handle.kind() != "filehandle"
                    && self.scalar(handle) == Never
                {
                    return Never;
                }
                let mut values = Vec::new();
                self.arguments(args, None, false, &mut values)
                    .map_or(Never, |_| {
                        let usage = index::TextUse::Builtin(name);
                        if args.is_empty() || matches!(args,[arg] if arg.kind()=="filehandle") {
                            let topic = self.incoming(&Binding::Named("$_".into()));
                            self.text_operand(site, &topic, usage);
                        }
                        for (arg, ty) in values {
                            self.text_operand(arg, &ty, usage);
                        }
                        result
                    })
            }
            Eval::Insert { front } => {
                self.append(site, name, front, args);
                result
            }
            Eval::Remove { front } => self.remove_item(site, args.first().copied(), front),
            Eval::ReplaceRange => self.splice(site, args),
            Eval::Delete => self.delete_slot(args),
            Eval::Keys | Eval::Values | Eval::Pair => self.project_container(site, args[0], spec),
            Eval::Stat(_) | Eval::FileTest => self.stat_call(site, spec, args),
            Eval::Open(count, handle) => {
                self.open_handle(count, handle, args);
                result
            }
            Eval::Buffer(dest) => {
                self.read_buffer(dest, &spec.sig.args, args);
                result
            }
            Eval::DecodeLayout => self.binary_template(site, args),
            Eval::AttachClass => self.attach_class(site, args),
            Eval::EditText => {
                self.edit_text(site, args);
                result
            }
            Eval::StackFrame(short) => self.stack_frame(args, result, short),
            Eval::Probe { .. } if matches!(args, [arg] if arg.kind() == "hash_element_expression") =>
            {
                self.probe_element(args[0]);
                result
            }
            Eval::ReverseList => {
                let values: Vec<_> = args.iter().map(|&arg| self.list_value(arg)).collect();
                let reversed = match values.as_slice() {
                    [Tuple(xs)] => Tuple(xs.iter().cloned().rev().collect()),
                    [Array(t)] if lists::spread_node(args[0]) => Array(t.clone()),
                    _ => values.into_iter().fold(Never, Ty::join).array(),
                };
                builtins::contexts(lists::scalar_projection(result), reversed)
            }
            Eval::Arguments | Eval::ReferenceKind | Eval::Probe { .. } => {
                let mut bindings = Bindings::new();
                let mut first = None;
                for (i, &arg) in args.iter().enumerate() {
                    let actual = if spec.max.is_some() || spec.text.is_some() {
                        self.scalar(arg)
                    } else {
                        self.list_value(arg)
                    };
                    if actual == Never {
                        return Never;
                    }
                    if spec.text == Some(i) {
                        self.text_operand(arg, &actual, index::TextUse::Builtin(name));
                    }
                    if let Some(want) = spec.sig.args.get(i)
                        && !matches!(want, Unknown | Any)
                    {
                        want.bind(&actual, &mut bindings);
                        self.check_arg(arg, &want.subst(&bindings), &actual, name);
                    }
                    if i == 0 {
                        first = Some(actual);
                    }
                }
                if !spec.sig.vars.is_empty() {
                    result = result.subst(&bindings);
                }
                if spec.propagate_undef {
                    let v = first.unwrap_or_else(|| self.incoming(&Binding::Named("$_".into())));
                    if v == Undef {
                        return Undef;
                    }
                    if v.definitely_defined() {
                        result = result.defined();
                    }
                }
                if spec
                    .defined_at_zero
                    .and_then(|i| args.get(i))
                    .is_some_and(|v| v.text() == "0")
                {
                    result = result.defined();
                }
                if let Some((arity, i, row)) = &spec.write
                    && count == *arity
                    && let Some(&arg) = args.get(*i)
                {
                    self.escaped(arg, true);
                    self.observe(site, name, row);
                }
                result
            }
        }
    }
}

//! Structural call constraints for open Perl parameters. We abstract the
//! operation over its argument, never guess a class from a method name.
//! A wrapper passes the same obligation on to its caller, rebasing argument
//! positions. The index bounds path length and the kinds of argument evidence.
use super::*;
use crate::types::Representation;
use index::{ArgumentKind, Demand, Operation, Projection, Step};

impl ArgumentKind {
    fn of(t: &Ty) -> Self {
        match t {
            Int => Self::Int,
            Num => Self::Number,
            Str => Self::Text,
            Bool => Self::Bool,
            Undef => Self::Absent,
            _ => Self::Dynamic,
        }
    }
    pub(super) fn ty(self) -> Ty {
        match self {
            Self::Int => Int,
            Self::Number => Num,
            Self::Text => Str,
            Self::Bool => Bool,
            Self::Absent => Undef,
            Self::Dynamic | Self::Input(_) => Unknown,
        }
    }
}
impl Check<'_> {
    // A plain aggregate in text context may produce an address rather
    // than the contents. Do not narrow unknown inputs, overloaded objects
    // or native lists. Keep observations separate from call constraints.
    pub(in crate::check) fn text_operand(
        &mut self,
        site: Expr<'_>,
        ty: &Ty,
        usage: index::TextUse,
    ) {
        if *ty == Unknown {
            if !self.body.params.past_decision
                && let Some(i) = self.input_position(site)
            {
                self.body.params.demands.text.insert((i, usage));
            }
            return;
        }
        if !matches!(
            ty.representation(),
            Some(Representation::Array | Representation::Hash)
        ) || lists::spread_node(site)
            || site.kind() == "hash"
            || self.instance(site).is_some()
        {
            return;
        }
        let operation = match usage {
            index::TextUse::Builtin(name) => name,
            index::TextUse::Pattern => "pattern",
            index::TextUse::FileTest => "file test",
        };
        self.out.emit(
            site.span(),
            "Unchecked",
            format!("{operation} may stringify {ty} instead of using its contents"),
        );
    }

    pub(in crate::check) fn input_position(&self, site: Expr<'_>) -> Option<usize> {
        if self.body.routine.is_empty() {
            return None;
        }
        if site.kind() == "scalar" {
            let slot = self.env.get(&self.program.binding(site))?;
            if self.body.flow.stores.contains(&slot.def.start) || slot.current != Unknown {
                return None;
            }
            return self.body.params.positions.get(&slot.def.start).copied();
        }
        self.body.direct_input(site)
    }

    fn argument_kind(&self, site: Expr<'_>, ty: &Ty) -> ArgumentKind {
        if *ty == Unknown
            && let Some(input) = self.input_position(site)
        {
            return ArgumentKind::Input(input);
        }
        ArgumentKind::of(ty)
    }

    // Rebase forwarded arguments into the caller's coordinates. Never
    // retain the callee's slot number when a wrapper reorders its inputs.
    pub(super) fn rebase(&self, call: &mut Operation, args: &[(Expr<'_>, Ty)]) {
        for arg in &mut call.arguments {
            if let ArgumentKind::Input(i) = *arg {
                *arg = args.get(i).map_or(ArgumentKind::Dynamic, |(site, t)| {
                    self.argument_kind(*site, t)
                });
            }
        }
    }

    pub(super) fn rebase_path(&self, path: &Projection, args: &[(Expr<'_>, Ty)]) -> Projection {
        let mut path = path.clone();
        for step in &mut path.steps {
            if let Step::Call(c) = step {
                self.rebase(c, args)
            }
        }
        path
    }

    pub(super) fn demand(
        &mut self,
        result: Expr<'_>,
        site: Expr<'_>,
        ty: &Ty,
        method: Option<&str>,
        args: &[(Expr<'_>, Ty)],
    ) -> bool {
        let Some(mut source) = self.open_projection(site, ty) else {
            return false;
        };
        let call = Operation {
            method: method.map(String::from),
            arguments: args
                .iter()
                .map(|(site, t)| self.argument_kind(*site, t))
                .collect(),
        };
        self.body.params.demands.calls.insert(Demand {
            source: source.clone(),
            call: call.clone(),
        });
        source.steps.push(Step::Call(call));
        source.scalar = false;
        self.remember_projection(result, source);
        self.unknown_effect();
        self.body.flow.facts = Default::default();
        for (a, _) in args {
            self.escaped(*a, false);
        }
        true
    }

    pub(super) fn check_member_args(&mut self, site: Expr<'_>, d: &Operation, expected: &[Ty]) {
        for (i, (want, kind)) in expected.iter().zip(&d.arguments).enumerate() {
            if matches!(want, Unknown | Any | Var(_)) {
                continue;
            }
            let got = kind.ty();
            let method = d.method.as_deref().unwrap_or("callback");
            match crate::subtype::check(&got, want, &self.given, None) {
                Verdict::Ok => (),
                Verdict::Error => self.out.emit(
                    site.span(),
                    "TypeMismatch",
                    format!(
                        "required {method} argument {}: expected {want}, got {got}",
                        i + 1
                    ),
                ),
                _ => self.out.emit(
                    site.span(),
                    "Unchecked",
                    format!("cannot verify required {method} argument {}", i + 1),
                ),
            }
        }
    }
    pub(super) fn check_demands(
        &mut self,
        call: Expr<'_>,
        demands: &index::Demands,
        args: &[(Expr<'_>, Ty)],
        positions: Positions,
        recursive: bool,
    ) {
        let mut missing: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
        for &input in &demands.interpolation {
            if positions.is_determined(input)
                && let Some((site, ty)) = args.get(input)
            {
                self.interpolate(*site, ty);
            }
        }
        for (tag, target) in &demands.numeric {
            let Some((site, ty)) = args.get(*target) else {
                continue;
            };
            if matches!(ty, Int | Num | Bool) || self.numeric_text(*site) {
                continue;
            }
            if !positions.is_determined(tag.input) {
                continue;
            }
            let key = args.get(tag.input).map(|a| a.0);
            if let Some(value) = key.and_then(crate::extension::literal) {
                if tag.values.iter().any(|v| v == value) {
                    self.check_arg(*site, &Num, ty, "tag-selected value");
                }
            } else if let Some(input) = key.and_then(|v| self.input_position(v))
                && let Some(to) = self.input_position(*site)
            {
                self.body.params.demands.numeric.insert((
                    index::Tag {
                        input,
                        values: tag.values.clone(),
                    },
                    to,
                ));
            } else {
                self.out.emit(
                    site.span(),
                    "Unchecked",
                    format!(
                        "cannot verify numeric argument {} for a dynamic tag",
                        target + 1
                    ),
                );
            }
        }
        for d in &demands.calls {
            let i = d.source.input;
            if !positions.is_determined(i) {
                continue;
            }
            if let Some((site, ty)) = args.get(i) {
                let path = self.rebase_path(&d.source, args);
                let mut op = d.call.clone();
                self.rebase(&mut op, args);
                if let Some(value) = self.project(*site, ty, &path)
                    && self.operation(value, &op, Some(*site), 0).is_some()
                {
                    continue;
                }
                // Re-entering a routine through a child value would grow
                // an obligation at every iteration. Report it at that edge.
                if let Some(base) = self.open_projection(*site, ty)
                    && (!recursive || base.steps.is_empty())
                    && let Some(source) = base.then(&path)
                    && source.can_extend()
                {
                    self.body
                        .params
                        .demands
                        .calls
                        .insert(Demand { source, call: op });
                    continue;
                }
            }
            missing.entry(i).or_default().insert(d.label());
        }
        for (i, members) in missing {
            self.unknown_effect();
            self.out.emit(
                args.get(i).map_or(call, |p| p.0).span(),
                "Unchecked",
                format!(
                    "cannot verify argument {} supports {}",
                    i + 1,
                    members.into_iter().collect::<Vec<_>>().join(", ")
                ),
            );
        }
    }
}

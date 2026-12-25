//! Structural call constraints for open Perl parameters. We abstract the
//! operation over its argument, never guess a class from a method name.
//! A wrapper passes the same obligation on to its caller. This finite set
//! (position, operation, arity) also bounds propagation around cycles.
use super::*;
use index::{ArgumentKind, Demand};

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
    fn ty(self) -> Ty {
        match self {
            Self::Int => Int,
            Self::Number => Num,
            Self::Text => Str,
            Self::Bool => Bool,
            Self::Absent => Undef,
            Self::Dynamic => Unknown,
        }
    }
}
impl Check<'_> {
    fn input_position(&self, site: Expr<'_>) -> Option<usize> {
        if !self.body.open_arguments || self.body.routine.is_empty() {
            return None;
        }
        if site.kind() == "scalar" {
            let slot = self.env.get(&self.program.binding(site))?;
            if self.body.stores.contains(&slot.def.start) || slot.current != Unknown {
                return None;
            }
            return self.body.inputs.get(&slot.def.start).copied();
        }
        if self.body.arguments == Arguments::Original
            && site.kind() == "array_element_expression"
            && site.text().starts_with("$_[")
        {
            return site.get("index").parse().ok();
        }
        (self.body.arguments == Arguments::Shifted(site.span().start)).then_some(0)
    }

    pub(super) fn demand(
        &mut self,
        site: Expr<'_>,
        ty: &Ty,
        method: Option<&str>,
        args: &[(Expr<'_>, Ty)],
    ) -> bool {
        let Some(input) = self.input_position(site) else {
            return false;
        };
        if *ty != Unknown || self.body.classes.get(input).is_some_and(|s| !s.is_empty()) {
            return false;
        }
        self.body.demands.calls.insert(Demand {
            input,
            method: method.map(String::from),
            arguments: args.iter().map(|(_, t)| ArgumentKind::of(t)).collect(),
        });
        self.body.uncertain = true;
        self.body.facts = Default::default();
        for (a, _) in args {
            self.escaped(*a, false);
        }
        true
    }

    fn check_member_args(&mut self, site: Expr<'_>, d: &Demand, expected: &[Ty]) {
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
    ) {
        let mut missing: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
        for (tag, target) in &demands.numeric {
            let Some((site, ty)) = args.get(*target) else {
                continue;
            };
            if matches!(ty, Int | Num | Bool) || self.numeric_text(*site) {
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
                self.body.demands.numeric.insert((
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
            let label = || {
                format!(
                    "{}/{}",
                    d.method.as_deref().unwrap_or("CALL"),
                    d.arguments.len()
                )
            };
            let Some((site, ty)) = args.get(d.input) else {
                missing.entry(d.input).or_default().insert(label());
                continue;
            };
            if let Some(method) = &d.method {
                if let Some(class) = self.receiver(*site, ty) {
                    if let Some(f) = self.hierarchy.resolve(&self.idx, &class, method) {
                        if d.arguments.len() + 1 >= f.minimum
                            && (f.variadic || d.arguments.len() < f.sig.args.len())
                        {
                            if f.annotated {
                                self.check_member_args(
                                    *site,
                                    d,
                                    f.sig.args.get(1..).unwrap_or_default(),
                                );
                            }
                            continue;
                        }
                    } else if let Some(spec) = self.api_method(&class, method)
                        && spec
                            .split_once('/')
                            .is_none_or(|(_, n)| d.arguments.len() >= n.parse().unwrap())
                    {
                        continue;
                    }
                }
            } else if let Fn(sig) = ty
                && (sig.implicit_args || sig.args.len() == d.arguments.len())
            {
                self.check_member_args(*site, d, &sig.args);
                continue;
            }
            if let Some(input) = self.input_position(*site)
                && self.body.classes.get(input).is_none_or(String::is_empty)
            {
                self.body
                    .demands
                    .calls
                    .insert(Demand { input, ..d.clone() });
            } else {
                missing.entry(d.input).or_default().insert(label());
            }
        }
        for (i, members) in missing {
            self.body.uncertain = true;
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

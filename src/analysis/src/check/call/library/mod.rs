//! Interpret resolved contracts on already evaluated arguments. A fallback
//! cannot establish purity, or remove the receiver from an unbound method.
mod json;
use super::*;
use crate::{
    stdlib::{
        Observation,
        api::{Contract, ResultSource},
    },
    types::reduction::Value,
};
impl Check<'_> {
    pub(super) fn library_call(
        &mut self,
        site: Expr<'_>,
        spec: &Contract,
        args: &[(Expr<'_>, Ty)],
        spread: bool,
        owner: Option<&str>,
    ) -> Ty {
        if spread {
            return self.unresolved(site, args, "library call depends on list expansion".into());
        }
        let (min, max) = (spec.min, spec.max.unwrap_or(usize::MAX));
        if !(min..=max).contains(&args.len()) {
            let expected = if min == max {
                min.to_string()
            } else if spec.max.is_none() {
                format!("at least {min}")
            } else {
                format!("{min}..{max}")
            };
            self.out.emit(
                site.span(),
                "ArityMismatch",
                format!("expected {expected} arguments, got {}", args.len()),
            );
            return Unknown;
        }
        match &spec.sig.effects {
            None => self.unknown_effect(),
            Some(row) if !row.is_empty() => self.observe(
                site,
                spec.effect_label.unwrap_or_else(|| site.get("function")),
                row,
            ),
            _ => (),
        }
        if let Some(row) = &spec.effect {
            self.observe(site, site.get("method"), row);
        }
        for (index, (arg, t)) in args.iter().enumerate() {
            let formal = spec.sig.args.get(index).or_else(|| spec.sig.args.last());
            if let Some(expected) = formal.filter(|t| **t != Any) {
                self.check_arg(*arg, expected, t, spec.input_label);
            }
        }
        if let Some((i, op, label)) = &spec.write {
            let (arg, t) = &args[*i];
            let ty = op
                .run(vec![Value::Type(t.clone())])
                .and_then(Value::ty)
                .unwrap_or_else(|reason| {
                    self.out.emit(arg.span(), "Unchecked", reason);
                    Unknown
                });
            self.mutate_slot(
                *arg,
                self.program.binding(*arg),
                Mutation::Replace(ty),
                label,
            );
        }
        if spec.comparison {
            self.body
                .tests
                .comparison_calls
                .insert((site.span().start, site.span().end));
        }
        if let Some(i) = spec.class
            && let Some(class) = self.class_literal(args[i].0)
        {
            self.body.tests.class_tests.insert(site.span().start, class);
        }
        match &spec.result {
            ResultSource::Declared => spec.sig.ret.clone(),
            ResultSource::Compute(f) => f
                .run(|obs| match obs {
                    Observation::Arity => Value::Int(isize::try_from(args.len()).ok()),
                    Observation::Result => Value::Type(spec.sig.ret.clone()),
                    Observation::Argument(i) => Value::Type(args[i].1.clone()),
                })
                .and_then(Value::ty)
                .unwrap_or_else(|reason| self.unresolved(site, args, reason)),
            ResultSource::Instance { optional } => {
                let Some(class) = site.field("invocant").filter(|v| v.kind() == "bareword") else {
                    return self.unresolved(site, args, "dynamic constructor class".into());
                };
                self.remember_instance(site, index::Instance::Fixed(class.text().into()));
                let ty = Named(class.text().into());
                if *optional { ty.nullable() } else { ty }
            }
            ResultSource::Method(i) => {
                let target = owner
                    .zip(crate::extension::literal(args[*i].0))
                    .and_then(|(pkg, method)| self.hierarchy.resolve(&self.idx, pkg, method));
                let loaded = target.is_some()
                    && site.field("invocant").is_some_and(|v| {
                        v.kind() == "bareword"
                            && self.body.tests.required_package.as_deref() == Some(v.text())
                    });
                let code = target.map_or_else(Ty::open_code, |f| Fn(Box::new(f.sig.clone())));
                if loaded { code } else { code.nullable() }
            }
            ResultSource::Json(i, message) => {
                let arg = args[*i].0;
                let text = crate::extension::literal(arg).or_else(|| {
                    match self.env.get(&self.program.binding(arg))?.shape.as_deref()? {
                        relations::Shape::Text(s) => Some(s.as_str()),
                        _ => None,
                    }
                });
                text.and_then(json::decode).unwrap_or_else(|| {
                    self.out.emit(arg.span(), "Unchecked", *message);
                    Unknown
                })
            }
        }
    }
}

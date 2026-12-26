//! Value-dependent contracts for external APIs. Package and import policy
//! lives in the call catalog. Never execute the target to infer a type.
mod json;
mod options;
use super::*;

use kataron_models::catalog::{Model, Operation};

impl Check<'_> {
    pub(super) fn library_call(
        &mut self,
        site: Expr<'_>,
        model: Model,
        args: &[(Expr<'_>, Ty)],
        spread: bool,
    ) -> Ty {
        let spec = model.contract(args.len());
        let (min, max) = spec.arity;
        if spread {
            return self.unresolved(site, args, "library call depends on list expansion".into());
        }
        if !(min..=max).contains(&args.len()) {
            self.out.emit(
                site.span(),
                "ArityMismatch",
                format!(
                    "expected {} arguments, got {}",
                    if min == max {
                        min.to_string()
                    } else if max == usize::MAX {
                        format!("at least {min}")
                    } else {
                        format!("{min}..{max}")
                    },
                    args.len()
                ),
            );
            return Unknown;
        }
        if let Some((reason, effect)) = spec.effect {
            self.observe(site, reason, &Effects::label(effect));
        }
        for (index, (arg, t)) in args.iter().enumerate() {
            if let Some((expected, label)) = spec.input_at(index) {
                self.check_arg(*arg, &expected, t, label);
            }
        }
        match spec.operation {
            Operation::Value(ty) => ty,
            Operation::PropagateUndef(ty) => match &args[0].1 {
                Undef => Undef,
                // The definedness of an opaque input remains opaque.
                // Only a known nullable path provides evidence for both arms.
                Unknown => Unknown,
                Any => ty.nullable(),
                arg if arg.defined() != *arg => ty.nullable(),
                _ => ty,
            },
            Operation::Constructor { nullable } => {
                let Some(class) = site.field("invocant").filter(|v| v.kind() == "bareword") else {
                    return self.unresolved(site, args, "dynamic constructor class".into());
                };
                self.remember_instance(site, index::Instance::Fixed(class.text().into()));
                let ty = Named(class.text().into());
                if nullable { ty.nullable() } else { ty }
            }
            Operation::Decode => {
                let arg = args[0].0;
                let text = crate::extension::literal(arg).or_else(|| {
                    match self.env.get(&self.program.binding(arg))?.shape.as_deref()? {
                        relations::Shape::Text(s) => Some(s.as_str()),
                        _ => None,
                    }
                });
                text.and_then(json::decode).unwrap_or_else(|| {
                    self.out.emit(
                        arg.span(),
                        "Unchecked",
                        "JSON input has no statically known shape",
                    );
                    Unknown
                })
            }
            Operation::Options => {
                let writes = match options::writes(args) {
                    Ok(writes) => writes,
                    Err(reason) => return self.unresolved(site, args, reason.into()),
                };
                for (var, ty) in writes {
                    self.mutate_slot(
                        var,
                        self.program.binding(var),
                        Mutation::Possible(ty),
                        "option destination",
                    );
                }
                Bool
            }
        }
    }
}

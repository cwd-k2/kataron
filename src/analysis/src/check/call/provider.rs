//! Project rules may use syntactic observations first and typed argument
//! observations later. Both passes use the same selection policy.
use super::*;

impl Check<'_> {
    pub(super) fn provider_target(
        &self,
        call: Call<'_, '_>,
        typed: Option<&[(Expr<'_>, Ty)]>,
        plan: &mut Resolution<'_>,
    ) -> Result<(), String> {
        let Some(key) = &plan.key else { return Ok(()) };
        let model = self.rules.call(key, call.nodes, typed, self.names)?;
        if model.modeled {
            plan.interface = None;
            plan.result_source = None;
            plan.returns_digits = false;
            if typed.is_none() {
                plan.numeric_context = false;
            }
            plan.target = match (model.signature, model.result) {
                (Some(sig), inferred) => Target::Checked(Signature {
                    positional: false,
                    minimum: sig.args.len(),
                    sig,
                    variadic: false,
                    inferred: inferred.map(Box::new),
                }),
                (None, Some(t)) => Target::Result(t),
                (None, None) => Target::Rejected,
            };
        }
        Ok(())
    }

    pub(super) fn refine_call(
        &mut self,
        call: Call<'_, '_>,
        plan: &mut Resolution<'_>,
        args: &[(Expr<'_>, Ty)],
    ) -> Result<(), String> {
        let Some(key) = plan.key.as_deref() else {
            return Ok(());
        };
        let mut extra = Effects::default();
        match self.rules.emissions(key, call.nodes, call.explicit(args)) {
            Ok(rows) => {
                for (label, steps) in rows {
                    extra.labels.insert(label.clone());
                    self.out.evidence.push(crate::Evidence {
                        span: call.site.span(),
                        goal: format!("{key} emits {label}"),
                        steps,
                    });
                }
            }
            Err(e) => {
                self.body.effects.mark_unknown();
                self.out.emit(call.site.span(), "InvalidDerivation", e);
            }
        }
        if plan.retry {
            self.provider_target(call, Some(args), plan)?;
        }
        if !extra.is_empty() {
            if let Target::Checked(target) = &mut plan.target
                && let Some(row) = &mut target.sig.effects
            {
                row.extend(&extra);
            } else {
                self.observe(call.site, call.name, &extra);
            }
        }
        Ok(())
    }

    pub(super) fn publish_call(
        &mut self,
        call: Call<'_, '_>,
        target: &Target,
        args: &[(Expr<'_>, Ty)],
    ) {
        let Some(key) = call.site.field("function") else {
            return;
        };
        let sig = match target {
            Target::Checked(checked) => {
                let mut sig = checked.sig.clone();
                if let Some(t) = &checked.inferred {
                    sig.ret = *t.clone();
                }
                sig
            }
            Target::Result(t) => Sig {
                implicit_args: false,
                requires: vec![],
                vars: vec![],
                args: args.iter().map(|(_, t)| t.clone()).collect(),
                ret: t.clone(),
                effects: None,
            },
            _ => return,
        };
        let def = self
            .lookup(call.name)
            .map(|f| f.def.clone())
            .unwrap_or_else(|| Location {
                file: self.path.into(),
                span: key.span(),
            });
        self.symbol(key, Fn(Box::new(sig)), def, false)
    }
}

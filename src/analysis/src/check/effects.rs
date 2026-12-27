//! Reconstruct the effects of one body from its immediate operations. Closures
//! have separate bodies. Constructing a closure never performs its effects.
use super::*;
use crate::{
    Evidence,
    rules::{Step, Term},
};

#[derive(Default, Clone)]
pub(super) struct EffectLog {
    observed: Effects,
    sources: Vec<Step>,
    uncertain: bool,
}

impl EffectLog {
    pub(super) fn inferred(self) -> Option<Effects> {
        (!self.uncertain).then_some(self.observed)
    }
    // Catch only Exn. Propagate unresolved operations and process exits.
    pub(super) fn absorb(&mut self, inner: Self, catch: bool, exits: bool) -> (Effects, bool) {
        self.uncertain |= inner.uncertain;
        let mut effects = inner.observed;
        let may_fail = catch
            && (effects.labels.remove("Exn")
                || inner.uncertain
                || !effects.vars.is_empty()
                || effects.has_products());
        if exits {
            effects.labels.insert("Exn".into());
        }
        (effects, may_fail)
    }
}

impl Check<'_> {
    pub(super) fn unknown_effect(&mut self) {
        self.capture_exit();
        self.body.effects.uncertain = true;
    }
    pub(super) fn observe(&mut self, site: Expr<'_>, reason: &str, effects: &Effects) {
        if effects.labels.contains("Exn") || !effects.vars.is_empty() || effects.has_products() {
            self.capture_exit();
        }
        self.body.effects.observed.extend(effects);
        self.body.effects.sources.push(Step {
            judgment: vec![
                "at".into(),
                Term::Atom(site.span().start.to_string()),
                reason.into(),
                Term::Atom(effects.to_string()),
            ],
            rule: Some("operation".into()),
            premises: vec![],
        });
    }
    pub(super) fn effect_application(
        &mut self,
        site: Expr<'_>,
        name: &str,
        sig: &crate::types::Sig,
        env: &Bindings,
        applied: &crate::types::Sig,
    ) {
        let mut steps = vec![];
        for key in sig.vars.iter().filter(|v| v.starts_with('!')) {
            let Some(EffectSet(row)) = env.get(key) else {
                return;
            };
            steps.push(Step {
                judgment: vec![
                    "bind".into(),
                    key.as_str().into(),
                    Term::Atom(row.to_string()),
                ],
                rule: Some("callback effects".into()),
                premises: vec![],
            });
        }
        if steps.is_empty() {
            return;
        }
        let Some(actual) = &applied.effects else {
            return;
        };
        let goal = format!("{name} [{}]", actual.notation());
        steps.push(Step {
            judgment: vec![
                "apply".into(),
                name.into(),
                Term::Atom(sig.to_string()),
                Term::Atom(applied.to_string()),
            ],
            rule: Some("effect substitution".into()),
            premises: (0..steps.len()).collect(),
        });
        self.out.evidence.push(Evidence {
            span: site.span(),
            goal,
            steps,
        });
    }
    pub(super) fn check_effects(&mut self, site: Expr<'_>, name: &str, bound: Option<&Effects>) {
        let got = &self.body.effects.observed;
        let mut steps = std::mem::take(&mut self.body.effects.sources);
        let goal = format!("{name} [{}]", got.notation());
        steps.push(Step {
            judgment: vec!["effects".into(), name.into(), Term::Atom(got.to_string())],
            rule: Some("effect union".into()),
            premises: (0..steps.len()).collect(),
        });
        if let Some(max) = bound {
            let Some(mut proof) = got.inclusion(max, &self.given) else {
                self.out.emit(
                    site.span(),
                    "EffectMismatch",
                    format!(
                        "{name} needs [{}], allowed [{}]",
                        got.notation(),
                        max.notation()
                    ),
                );
                return;
            };
            let offset = steps.len();
            for step in &mut proof {
                for i in &mut step.premises {
                    *i += offset;
                }
            }
            proof.last_mut().unwrap().premises.insert(0, offset - 1);
            steps.extend(proof);
        }
        if self.body.effects.uncertain {
            if bound.is_some() {
                self.out
                    .emit(site.span(), "Unproven", "cannot establish the effect bound");
            }
            return;
        }
        self.out.evidence.push(Evidence {
            span: site.span(),
            goal: bound.map_or_else(
                || goal.clone(),
                |max| format!("{name} IsSubset<{}, {}>", got.notation(), max.notation()),
            ),
            steps,
        });
    }
}

//! Source claims and instantiated function requirements share a proof context.
mod atomic;
mod replay;
use crate::{Evidence, Report, Span, rules::Rules, types::Judgment};
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Obligation {
    span: Span,
    goal: Judgment,
    given: Vec<Judgment>,
}

impl Report {
    pub(crate) fn require(&mut self, span: Span, goal: &Judgment, given: &[Judgment]) {
        self.pending.push(Obligation {
            span,
            goal: goal.clone(),
            given: given.to_vec(),
        });
    }

    // Only the final inference pass discharges obligations. Provisional
    // argument types must not create stale failures or exported witnesses.
    pub(crate) fn finish<'a>(
        &mut self,
        environment: impl Fn(usize) -> &'a Rules,
        supplied: Option<&[Evidence]>,
    ) {
        let pending = std::mem::take(&mut self.pending);
        // Body inference and provider observations are reconstructed from the
        // source snapshot. Never accept a submitted observation as an input.
        let traces = std::mem::take(&mut self.evidence);
        if supplied.is_some_and(|xs| xs.len() != pending.len() + traces.len()) {
            self.emit(0..0, "InvalidProof", "wrong number of source proofs");
            return;
        }
        if supplied.is_some_and(|xs| xs[pending.len()..] != traces) {
            self.emit(0..0, "InvalidProof", "incorrect effect inference trace");
            return;
        }
        for (i, request) in pending.into_iter().enumerate() {
            let rules = environment(request.span.start);
            let evidence = match supplied {
                Some(xs) => request.verify(rules, &xs[i]).map(|()| xs[i].clone()),
                None => request.derive(rules),
            };
            match evidence {
                Ok(e) => self.evidence.push(e),
                Err(e) => self.emit(
                    request.span,
                    if supplied.is_some() {
                        "InvalidProof"
                    } else {
                        "Unproven"
                    },
                    format!("{}: {e}", request.goal.notation()),
                ),
            }
        }
        self.evidence.extend(traces);
    }
}
impl Obligation {
    fn all(
        &self,
        goals: &[Judgment],
        given: &[Judgment],
        rules: &Rules,
        rule: &str,
    ) -> Result<Vec<crate::rules::Step>, String> {
        let mut steps = vec![];
        let mut premises = vec![];
        for goal in goals {
            let mut child = Self {
                span: self.span.clone(),
                goal: goal.clone(),
                given: given.into(),
            }
            .derive(rules)?
            .steps;
            for step in &mut child {
                for i in &mut step.premises {
                    *i += steps.len()
                }
            }
            steps.extend(child);
            if let Some(i) = steps.len().checked_sub(1) {
                premises.push(i)
            }
        }
        steps.push(crate::rules::Step {
            judgment: vec![self.goal.notation().as_str().into()],
            rule: Some(rule.into()),
            premises,
        });
        Ok(steps)
    }
    fn derive(&self, rules: &Rules) -> Result<Evidence, String> {
        let goal = self.goal.notation();
        let steps = match &self.goal {
            Judgment::Or(arms) => {
                let mut chosen = None;
                for arm in arms {
                    if let Ok(steps) = self.all(arm, &self.given, rules, "disjunction") {
                        chosen = Some(steps);
                        break;
                    }
                }
                chosen.ok_or("no provable alternative")?
            }
            Judgment::Implies(a, b) => {
                let mut local = self.given.clone();
                local.extend(a.clone());
                self.all(b, &local, rules, "implication introduction")?
            }
            _ => self.atomic(rules, None)?,
        };
        Ok(Evidence {
            span: self.span.clone(),
            goal,
            steps,
        })
    }
}

impl Obligation {
    pub(crate) fn dependencies(&self, keys: &mut std::collections::BTreeSet<String>) {
        let mut work = vec![&self.goal];
        while let Some(j) = work.pop() {
            match j {
                Judgment::Predicate(name, _) => {
                    keys.insert(crate::rules::predicate_key(name));
                }
                Judgment::Or(arms) => work.extend(arms.iter().flatten()),
                Judgment::Implies(_, conclusions) => work.extend(conclusions),
                _ => {}
            }
        }
    }
}

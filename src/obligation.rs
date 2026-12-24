//! Source claims and instantiated function requirements share a proof context.
use crate::{
    Evidence, Report, Span,
    extension::literal,
    rules::Rules,
    signature,
    syntax::Expr,
    types::{Judgment, Names, Verdict},
};

pub(crate) fn claim(n: Expr<'_>, names: &Names, out: &mut Report) {
    let args = n.field("arguments").map(Expr::list).unwrap_or_default();
    let [arg] = args.as_slice() else {
        out.emit(
            n.span(),
            "InvalidClaim",
            "prove takes one literal proposition",
        );
        return;
    };
    match literal(*arg)
        .ok_or_else(|| "expected a literal proposition".to_owned())
        .and_then(|s| signature::judgment(s, names))
    {
        Ok(goal) => out.require(n.span(), &goal, &[]),
        Err(e) => out.emit(n.span(), "InvalidClaim", e),
    }
}

#[derive(Debug)]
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
    pub(crate) fn finish(&mut self, rules: &Rules, supplied: Option<&[Evidence]>) {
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
            match request.solve(rules, supplied.map(|xs| &xs[i])) {
                Ok(e) => self.evidence.push(e),
                Err(e) => self.emit(
                    request.span,
                    if supplied.is_some() {
                        "InvalidProof"
                    } else {
                        "Unproven"
                    },
                    format!("{}: {e}", request.goal),
                ),
            }
        }
        self.evidence.extend(traces);
    }
}
impl Obligation {
    fn solve(&self, rules: &Rules, proof: Option<&Evidence>) -> Result<Evidence, String> {
        let goal = self.goal.to_string();
        if proof.is_some_and(|p| p.goal != goal || p.span != self.span) {
            return Err("wrong source position or proposition".into());
        }
        let steps = match &self.goal {
            Judgment::Effects(Some(a), Some(b)) => {
                let trace = a.inclusion(b, &self.given).ok_or("effect bound exceeded")?;
                if proof.is_some_and(|p| p.steps != trace) {
                    return Err("incorrect effect proof".into());
                }
                trace
            }
            Judgment::Subtype(a, b) if !a.uncertain() && !b.uncertain() => {
                let mut trace = vec![];
                if crate::subtype::check(a, b, &self.given, Some(&mut trace)) != Verdict::Ok {
                    return Err("no structural derivation".into());
                }
                if proof.is_some_and(|p| p.steps != trace) {
                    return Err("incorrect structural proof".into());
                }
                trace
            }
            Judgment::Predicate(name, args)
                if name == "IsDisjoint"
                    && matches!(
                        args.as_slice(),
                        [
                            crate::types::Ty::EffectSet(_),
                            crate::types::Ty::EffectSet(_)
                        ]
                    ) =>
            {
                let [
                    crate::types::Ty::EffectSet(a),
                    crate::types::Ty::EffectSet(b),
                ] = args.as_slice()
                else {
                    unreachable!()
                };
                if !a.vars.is_empty() || !b.vars.is_empty() || !a.labels.is_disjoint(&b.labels) {
                    return Err("effects are not provably disjoint".into());
                }
                let trace = vec![crate::rules::Step {
                    rule: Some("disjoint effect labels".into()),
                    premises: vec![],
                    judgment: vec![goal.as_str().into()],
                }];
                if proof.is_some_and(|p| p.steps != trace) {
                    return Err("incorrect disjointness proof".into());
                }
                trace
            }
            Judgment::Predicate(name, args) if !args.iter().any(|t| t.uncertain()) => {
                rules.witness(name, args, &self.given, proof.map(|p| p.steps.as_slice()))?
            }
            _ => return Err("missing type evidence".into()),
        };
        Ok(Evidence {
            span: self.span.clone(),
            goal,
            steps,
        })
    }
}

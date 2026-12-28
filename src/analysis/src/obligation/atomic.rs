//! Atomic judgments have no choice of logical branch. For a submitted
//! proof, rule predicates replay the cited derivation and the structural
//! and effect relations independently reconstruct their canonical steps.
use super::*;
use crate::{rules::Step, types::Verdict};

impl Obligation {
    pub(super) fn atomic(
        &self,
        rules: &Rules,
        proof: Option<&[Step]>,
    ) -> Result<Vec<Step>, String> {
        let goal = self.goal.notation();
        let leaf = |name: &str| {
            vec![crate::rules::Step {
                rule: Some(name.into()),
                premises: vec![],
                judgment: vec![goal.as_str().into()],
            }]
        };
        let steps = match &self.goal {
            Judgment::Decision(_, p, v) => {
                if crate::check::decide(p, v) != Some(true) {
                    return Err("predicate is false or undecidable".into());
                }
                leaf("literal decision")
            }
            Judgment::Equal(a, b) => {
                if a.uncertain() || a != b {
                    return Err("types are not equal".into());
                }
                leaf("type equality")
            }
            Judgment::Disjoint(crate::types::Ty::EffectSet(a), crate::types::Ty::EffectSet(b)) => {
                if a.clone()
                    .product(b.clone(), true)
                    .inclusion(&Default::default(), &self.given)
                    .is_none()
                {
                    return Err("effects are not provably disjoint".into());
                }
                leaf("disjoint effect labels")
            }
            Judgment::Disjoint(a, b) => {
                if a.uncertain()
                    || b.uncertain()
                    || a.clone().meet(b.clone()) != crate::types::Ty::Never
                {
                    return Err("types may overlap".into());
                }
                leaf("empty intersection")
            }
            Judgment::Effects(Some(a), Some(b)) => {
                let trace = a.inclusion(b, &self.given).ok_or("effect bound exceeded")?;
                if proof.is_some_and(|p| p != trace) {
                    return Err("incorrect effect proof".into());
                }
                trace
            }
            Judgment::Subtype(a, b) if !a.uncertain() && !b.uncertain() => {
                let mut trace = vec![];
                if crate::subtype::check(a, b, &self.given, Some(&mut trace)) != Verdict::Ok {
                    return Err("no structural derivation".into());
                }
                if proof.is_some_and(|p| p != trace) {
                    return Err("incorrect structural proof".into());
                }
                trace
            }
            Judgment::Predicate(name, args) if !args.iter().any(|t| t.uncertain()) => {
                rules.witness(name, args, &self.given, proof)?
            }
            _ => return Err("missing type evidence".into()),
        };

        if proof.is_some_and(|p| p != steps) {
            return Err("proof trace differs from derivation".into());
        }
        Ok(steps)
    }
}

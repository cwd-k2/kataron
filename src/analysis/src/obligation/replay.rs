//! Verify compound source proofs using only submitted child derivations.
//! Each conjunct occupies one contiguous segment and may cite only its own
//! earlier steps. Assumptions are scoped to the implication's conclusions.
use super::*;
use crate::rules::Step;

impl Obligation {
    pub(super) fn verify(&self, rules: &Rules, proof: &Evidence) -> Result<(), String> {
        if proof.span != self.span || proof.goal != self.goal.notation() {
            return Err("wrong source position or proposition".into());
        }
        self.replay(rules, &proof.steps)
    }

    fn replay(&self, rules: &Rules, steps: &[Step]) -> Result<(), String> {
        let rule = match &self.goal {
            Judgment::Implies(..) => "implication introduction",
            Judgment::Or(_) => "disjunction",
            _ => return self.atomic(rules, Some(steps)).map(|_| ()),
        };
        let (root, body) = steps.split_last().ok_or("missing conclusion")?;
        if root.rule.as_deref() != Some(rule)
            || root.judgment != [self.goal.notation().as_str().into()]
        {
            return Err("wrong compound conclusion".into());
        }
        let mut start = 0;
        let mut segments = vec![];
        for &end in &root.premises {
            if end < start || end >= body.len() {
                return Err("invalid proof boundary".into());
            }
            let mut children = body[start..=end].to_vec();
            for (i, child) in children.iter_mut().enumerate() {
                for p in &mut child.premises {
                    *p = p
                        .checked_sub(start)
                        .filter(|&id| id < i)
                        .ok_or("non-local proof premise")?;
                }
            }
            segments.push(children);
            start = end + 1;
        }
        if start != body.len() {
            return Err("unused proof segment".into());
        }
        let check = |goals: &[Judgment], given: &[Judgment]| -> Result<(), String> {
            if goals.len() != segments.len() {
                return Err("wrong number of conjuncts".into());
            }
            for (goal, child) in goals.iter().zip(&segments) {
                Self {
                    span: self.span.clone(),
                    goal: goal.clone(),
                    given: given.into(),
                }
                .replay(rules, child)?;
            }
            Ok(())
        };
        match &self.goal {
            Judgment::Implies(a, b) => {
                let mut given = self.given.clone();
                given.extend_from_slice(a);
                check(b, &given)
            }
            Judgment::Or(arms) if arms.iter().any(|arm| check(arm, &self.given).is_ok()) => Ok(()),
            _ => Err("proof establishes no alternative".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Ty::{Int, Str};

    #[test]
    fn replay_accepts_the_proved_arm_and_rejects_cross_branch_evidence() {
        let rules = Rules::default();
        let equality =
            |v: crate::types::Ty| Judgment::Predicate("IsEqual".into(), vec![v.clone(), v]);
        let one = equality(Int);
        let two = equality(Str);
        let claim = Obligation {
            span: 5..20,
            goal: Judgment::Or(vec![vec![one], vec![two.clone(), two.clone()]]),
            given: vec![],
        };
        let mut proof = claim.derive(&rules).unwrap();
        assert_eq!(proof.steps.len(), 2);
        proof.steps = claim
            .all(&[two.clone(), two], &[], &rules, "disjunction")
            .unwrap();
        claim.verify(&rules, &proof).unwrap();
        let mut bad = proof.clone();
        bad.steps[1].premises.push(0);
        assert!(claim.verify(&rules, &bad).is_err());
        proof.steps.last_mut().unwrap().premises[0] = usize::MAX;
        assert!(claim.verify(&rules, &proof).is_err());
    }

    #[test]
    fn implication_premises_are_local_and_never_regenerated() {
        let rules = Rules::parse([br#"{"version":2,"rules":[]}"#.as_slice()]).unwrap();
        let fact = Judgment::Predicate("Local".into(), vec![Int]);
        let claim = Obligation {
            span: 1..3,
            goal: Judgment::Implies(vec![fact.clone()], vec![fact]),
            given: vec![],
        };
        let mut proof = claim.derive(&rules).unwrap();
        claim.verify(&rules, &proof).unwrap();
        proof.steps[0].judgment[0] = "Unrelated".into();
        assert!(claim.verify(&rules, &proof).is_err());
    }
}

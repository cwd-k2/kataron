//! A row is a finite union of labels and rigid variables. An omitted row is
//! represented by None on Sig, never by the empty set.
use super::*;
use crate::rules::{Step, Term};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Effects {
    pub labels: BTreeSet<String>,
    pub vars: BTreeSet<String>,
}

impl fmt::Display for Effects {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.labels.is_empty() && self.vars.len() == 1 {
            return write!(f, "!{}", self.vars.first().unwrap());
        }
        let items = self
            .labels
            .iter()
            .cloned()
            .chain(self.vars.iter().map(|v| format!("..{v}")));
        write!(f, "![{}]", items.collect::<Vec<_>>().join(", "))
    }
}

impl Effects {
    pub fn label(name: &str) -> Self {
        Self {
            labels: BTreeSet::from([name.into()]),
            ..Self::default()
        }
    }
    pub fn is_empty(&self) -> bool {
        self.labels.is_empty() && self.vars.is_empty()
    }
    pub fn extend(&mut self, other: &Self) {
        self.labels.extend(other.labels.iter().cloned());
        self.vars.extend(other.vars.iter().cloned());
    }
    fn subset(&self, other: &Self) -> bool {
        self.labels.is_subset(&other.labels) && self.vars.is_subset(&other.vars)
    }

    // Shared callback variables accumulate the least union of observed effects.
    // Missing evidence poisons the whole binding, even after a known input.
    pub(crate) fn bind(&self, actual: Option<&Self>, env: &mut Bindings) {
        for v in &self.vars {
            let slot = env
                .entry(format!("!{v}"))
                .or_insert_with(|| EffectSet(Self::default()));
            if let Some(row) = actual {
                if let EffectSet(set) = slot {
                    set.labels
                        .extend(row.labels.difference(&self.labels).cloned());
                    set.vars.extend(row.vars.iter().cloned());
                }
            } else {
                *slot = Unknown;
            }
        }
    }
    pub(crate) fn subst(&self, env: &Bindings) -> Option<Self> {
        let mut result = Self {
            labels: self.labels.clone(),
            ..Default::default()
        };
        for v in &self.vars {
            let EffectSet(row) = env.get(&format!("!{v}"))? else {
                return None;
            };
            result.extend(row);
        }
        Some(result)
    }

    // Compute the variables known to fit the requested ceiling. Starting
    // with the ceiling itself prevents circular assumptions proving a bound.
    pub(crate) fn inclusion(&self, max: &Self, given: &[Judgment]) -> Option<Vec<Step>> {
        let mut allowed = max.clone();
        let mut steps = vec![];
        while !self.subset(&allowed) {
            let mut changed = false;
            for j in given {
                let Judgment::Effects(Some(a), Some(b)) = j else {
                    continue;
                };
                if b.subset(&allowed) && !a.subset(&allowed) {
                    steps.push(a.step(b, "effect assumption", vec![]));
                    allowed.extend(a);
                    changed = true;
                }
            }
            if !changed {
                return None;
            }
        }
        steps.push(self.step(max, "effect inclusion", (0..steps.len()).collect()));
        Some(steps)
    }
    fn step(&self, max: &Self, rule: &str, premises: Vec<usize>) -> Step {
        Step {
            rule: Some(rule.into()),
            judgment: vec![
                "<:".into(),
                Term::Atom(self.to_string()),
                Term::Atom(max.to_string()),
            ],
            premises,
        }
    }
}

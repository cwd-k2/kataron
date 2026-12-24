//! A row is a finite union of labels and rigid variables. An omitted row is
//! represented by None on Sig, never by the empty set.
use super::*;
use crate::rules::{Step, Term};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Effects {
    pub labels: BTreeSet<String>,
    pub vars: BTreeSet<String>,
    // A union of delayed products. Reduce to labels as soon as both
    // operands are known. Keep unknown operands distinct from Pure.
    pub(crate) products: Vec<Product>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Product {
    left: Effects,
    right: Effects,
    intersection: bool,
}

impl fmt::Display for Effects {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.products.is_empty() {
            return write!(f, "![{}]", self.notation());
        }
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
        self.labels.is_empty() && self.vars.is_empty() && self.products.is_empty()
    }
    pub fn extend(&mut self, other: &Self) {
        self.labels.extend(other.labels.iter().cloned());
        self.vars.extend(other.vars.iter().cloned());
        for term in &other.products {
            if !self.products.contains(term) {
                self.products.push(term.clone())
            }
        }
    }
    fn subset(&self, other: &Self) -> bool {
        self.labels.is_subset(&other.labels)
            && self.vars.is_subset(&other.vars)
            && self
                .products
                .iter()
                .all(|term| other.products.contains(term))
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
                    let mut rest = row.clone();
                    rest.labels.retain(|l| !self.labels.contains(l));
                    set.extend(&rest);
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
        for term in &self.products {
            let left = term.left.subst(env)?;
            let right = term.right.subst(env)?;
            result.extend(&left.product(right, term.intersection));
        }
        Some(result)
    }

    // Compute the variables known to fit the requested ceiling. Starting
    // with the ceiling itself prevents circular assumptions proving a bound.
    pub(crate) fn inclusion(&self, max: &Self, given: &[Judgment]) -> Option<Vec<Step>> {
        if !self.products.is_empty()
            || !max.products.is_empty()
            || given.iter().any(|g| match g {
                Judgment::Predicate(n, _) => n == "IsDisjoint",
                Judgment::Effects(Some(a), Some(b)) => {
                    !a.products.is_empty() || !b.products.is_empty()
                }
                _ => false,
            })
        {
            if self.subset(max) || self.entails(max, given) {
                let mut proof = given
                    .iter()
                    .filter_map(|g| {
                        if let Judgment::Predicate(n, args) = g {
                            if n == "IsDisjoint" {
                                if let [EffectSet(a), EffectSet(b)] = args.as_slice() {
                                    return Some(a.clone().product(b.clone(), true).step(
                                        &Self::default(),
                                        "disjoint assumption",
                                        vec![],
                                    ));
                                }
                            }
                        }
                        if let Judgment::Effects(Some(a), Some(b)) = g {
                            Some(a.step(b, "effect assumption", vec![]))
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>();
                proof.push(self.step(max, "effect set algebra", (0..proof.len()).collect()));
                return Some(proof);
            }
            return None;
        }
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

impl Product {
    pub(crate) fn notation(&self) -> String {
        format!(
            "({} {} {})",
            self.left.notation(),
            if self.intersection { "&" } else { "-" },
            self.right.notation()
        )
    }
}
impl Effects {
    pub(crate) fn cost(&self) -> usize {
        1 + self.labels.len()
            + self.vars.len()
            + self
                .products
                .iter()
                .map(|p| p.left.cost() + p.right.cost())
                .sum::<usize>()
    }
    pub(crate) fn product(mut self, rhs: Self, intersection: bool) -> Self {
        if self == rhs {
            return if intersection { self } else { Self::default() };
        }
        if self.is_empty() || rhs.is_empty() {
            return if intersection { Self::default() } else { self };
        }
        if self.vars.is_empty()
            && rhs.vars.is_empty()
            && self.products.is_empty()
            && rhs.products.is_empty()
        {
            self.labels
                .retain(|label| rhs.labels.contains(label) == intersection);
            return self;
        }
        Self {
            products: vec![Product {
                left: self,
                right: rhs,
                intersection,
            }],
            ..Default::default()
        }
    }
    fn collect<'a>(&'a self, labels: &mut BTreeSet<&'a str>, vars: &mut BTreeSet<&'a str>) {
        labels.extend(self.labels.iter().map(String::as_str));
        vars.extend(self.vars.iter().map(String::as_str));
        for term in &self.products {
            term.left.collect(labels, vars);
            term.right.collect(labels, vars);
        }
    }
    fn contains(&self, label: &str, vars: &[&str], mask: usize) -> bool {
        self.labels.contains(label)
            || self.vars.iter().any(|v| {
                vars.binary_search(&v.as_str())
                    .is_ok_and(|i| mask & (1 << i) != 0)
            })
            || self.products.iter().any(|p| {
                p.left.contains(label, vars, mask)
                    && p.right.contains(label, vars, mask) == p.intersection
            })
    }
    // Set inclusion is pointwise. One fresh label represents every label
    // absent from the expression. Exhaustion never grants a proof.
    fn entails(&self, max: &Self, given: &[Judgment]) -> bool {
        let mut labels = BTreeSet::from([""]);
        let mut vars = BTreeSet::new();
        let conditions = given
            .iter()
            .filter_map(|g| match g {
                Judgment::Effects(Some(a), Some(b)) => Some((a, b, true)),
                Judgment::Predicate(n, args) if n == "IsDisjoint" => {
                    if let [EffectSet(a), EffectSet(b)] = args.as_slice() {
                        Some((a, b, false))
                    } else {
                        None
                    }
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        let mut cost = 0usize;
        for row in [self, max]
            .into_iter()
            .chain(conditions.iter().flat_map(|(x, y, _)| [*x, *y]))
        {
            row.collect(&mut labels, &mut vars);
            cost += row.cost();
        }
        if vars.len() > 14 || (cost * labels.len()) > (1_000_000 >> vars.len()) {
            return false;
        }
        let vars = vars.into_iter().collect::<Vec<_>>();
        labels.into_iter().all(|l| {
            (0..1 << vars.len()).all(|m| {
                !self.contains(l, &vars, m)
                    || max.contains(l, &vars, m)
                    || conditions.iter().any(|(a, b, want)| {
                        a.contains(l, &vars, m) && b.contains(l, &vars, m) != *want
                    })
            })
        })
    }
}

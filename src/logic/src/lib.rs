//! Positive first-order clauses. A variable is bound by a premise before
//! substitution. No relation here knows about Perl, types or subtyping.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type Result<T> = std::result::Result<T, String>;
#[derive(Debug, Clone, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Term {
    Atom(String),
    List(Vec<Term>),
}
use Term::*;
impl From<&str> for Term {
    fn from(s: &str) -> Self {
        Atom(s.into())
    }
}
pub type Row = Vec<Term>;
/// Total atom bytes plus one unit for every term, including lists.
pub const MAX_ROW_SIZE: usize = 8192;
type Env = BTreeMap<String, Term>;
const FUEL: usize = 100_000;
const MAX_ROWS: usize = 4096;
fn charge(budget: &mut usize, n: usize) -> Result<()> {
    *budget = budget.checked_sub(n).ok_or("inference budget exhausted")?;
    Ok(())
}
fn variable(s: &str) -> bool {
    s.starts_with('?') && s.len() > 1
}
impl Term {
    pub fn text(&self) -> Result<&str> {
        if let Atom(s) = self {
            Ok(s)
        } else {
            Err("expected atom".into())
        }
    }
    fn visit(&self, depth: usize, vars: &mut BTreeSet<String>, size: &mut usize) -> Result<()> {
        if depth > 24 {
            return Err("term depth limit".into());
        }
        charge(size, 1)?;
        match self {
            Atom(s) => {
                charge(size, s.len())?;
                if variable(s) {
                    vars.insert(s.clone());
                }
            }
            List(xs) => {
                for x in xs {
                    x.visit(depth + 1, vars, size)?
                }
            }
        }
        Ok(())
    }
    fn matches(&self, value: &Term, env: &mut Env) -> bool {
        match (self, value) {
            (Atom(name), _) if variable(name) => match env.get(name) {
                Some(t) => t == value,
                None => {
                    env.insert(name.clone(), value.clone());
                    true
                }
            },
            (List(pattern), List(actual)) => unify(pattern, actual, env),
            _ => self == value,
        }
    }
    fn instantiate(&self, env: &Env, budget: &mut usize) -> Result<Term> {
        match self {
            Atom(s) if variable(s) => {
                let t = env.get(s).ok_or("unbound variable")?;
                t.visit(0, &mut BTreeSet::new(), budget)?;
                Ok(t.clone())
            }
            Atom(s) => {
                charge(budget, 1 + s.len())?;
                Ok(self.clone())
            }
            List(xs) => {
                charge(budget, 1)?;
                Ok(List(instantiate(xs, env, budget)?))
            }
        }
    }
}
fn instantiate(xs: &Row, env: &Env, budget: &mut usize) -> Result<Row> {
    xs.iter().map(|t| t.instantiate(env, budget)).collect()
}
fn unify(pattern: &Row, actual: &Row, env: &mut Env) -> bool {
    pattern.len() == actual.len() && pattern.iter().zip(actual).all(|(p, x)| p.matches(x, env))
}
fn inspect(row: &Row) -> Result<BTreeSet<String>> {
    let name = row.first().ok_or("empty judgment")?.text()?;
    if variable(name) || name.is_empty() || row.len() > 32 {
        return Err("invalid judgment".into());
    }
    let mut vars = BTreeSet::new();
    let mut remaining = MAX_ROW_SIZE;
    for x in row {
        x.visit(0, &mut vars, &mut remaining)?
    }
    Ok(vars)
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clause {
    pub name: String,
    pub head: Row,
    pub body: Vec<Row>,
}
impl Clause {
    pub fn validate(&self) -> Result<()> {
        if self.name.is_empty() || self.name.len() > 256 || self.body.len() > 16 {
            return Err("invalid clause name or premise count".into());
        }
        let mut bound = BTreeSet::new();
        for premise in &self.body {
            bound.extend(inspect(premise)?)
        }
        if !inspect(&self.head)?.is_subset(&bound) {
            return Err(format!("unbound conclusion variable in {}", self.name));
        }
        Ok(())
    }
}
pub fn ground(row: &Row) -> Result<()> {
    if inspect(row)?.is_empty() {
        Ok(())
    } else {
        Err("expected ground judgment".into())
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub judgment: Row,
    pub rule: Option<String>,
    pub premises: Vec<usize>,
}
pub type Program = BTreeMap<String, Clause>;

// The checker accepts a topologically ordered DAG, never a claimed success flag.
// Reconstruct bindings solely from the cited earlier judgments.
pub fn replay(program: &Program, inputs: &BTreeSet<Row>, steps: &[Step], goal: &Row) -> Result<()> {
    if steps.len() > MAX_ROWS {
        return Err("proof too large".into());
    }
    for (i, step) in steps.iter().enumerate() {
        inspect(&step.judgment)?;
        let Some(name) = &step.rule else {
            if !step.premises.is_empty() || !inputs.contains(&step.judgment) {
                return Err("unknown input".into());
            }
            continue;
        };
        let clause = program.get(name).ok_or("unknown proof rule")?;
        if step.premises.len() != clause.body.len() {
            return Err("wrong premise count".into());
        }
        let mut env = Env::new();
        for (pattern, &id) in clause.body.iter().zip(&step.premises) {
            if id >= i || !unify(pattern, &steps[id].judgment, &mut env) {
                return Err("invalid proof premise".into());
            }
        }
        if instantiate(&clause.head, &env, &mut { MAX_ROW_SIZE })? != step.judgment {
            return Err("incorrect conclusion".into());
        }
    }
    if steps.last().map(|s| &s.judgment) != Some(goal) {
        return Err("wrong proof goal".into());
    }
    Ok(())
}

#[derive(Default, Clone, Debug)]
pub struct Database {
    steps: Vec<Step>,
    index: BTreeMap<String, Vec<usize>>,
    known: BTreeMap<Row, usize>,
}
impl Database {
    pub fn rows(&self, relation: &str) -> impl Iterator<Item = &[Term]> {
        self.index
            .get(relation)
            .into_iter()
            .flatten()
            .map(|&id| &self.steps[id].judgment[1..])
    }
    fn insert(&mut self, step: Step) -> Result<()> {
        if self.known.contains_key(&step.judgment) {
            return Ok(());
        }
        if self.steps.len() >= MAX_ROWS {
            return Err("inference row limit".into());
        }
        inspect(&step.judgment)?;
        let id = self.steps.len();
        self.index
            .entry(step.judgment[0].text()?.to_owned())
            .or_default()
            .push(id);
        self.known.insert(step.judgment.clone(), id);
        self.steps.push(step);
        Ok(())
    }
    // Check the shared DAG once, including aliases and other intermediate
    // conclusions. Keep per-goal expansion out of ordinary CLI and LSP checks.
    pub fn validate(&self, program: &Program, inputs: &BTreeSet<Row>) -> Result<()> {
        if let Some(last) = self.steps.last() {
            replay(program, inputs, &self.steps, &last.judgment)?;
        }
        Ok(())
    }
    pub fn contains(&self, goal: &Row) -> bool {
        self.known.contains_key(goal)
    }
    fn require(&self, goal: &Row) -> Result<usize> {
        self.known
            .get(goal)
            .copied()
            .ok_or_else(|| format!("unproved goal {}", serde_json::to_string(goal).unwrap()))
    }
    pub fn proof(&self, goal: &Row) -> Result<Vec<Step>> {
        let id = self.require(goal)?;
        let mut selected = BTreeSet::new();
        let mut todo = vec![id];
        while let Some(i) = todo.pop() {
            if selected.insert(i) {
                todo.extend(&self.steps[i].premises)
            }
        }
        let mut remap = BTreeMap::new();
        let mut proof = vec![];
        for i in selected {
            let mut step = self.steps[i].clone();
            for j in &mut step.premises {
                *j = remap[j]
            }
            remap.insert(i, proof.len());
            proof.push(step)
        }
        Ok(proof)
    }
    pub fn solve(&mut self, program: &Program, inputs: Vec<Row>) -> Result<()> {
        let mut start = self.steps.len();
        let initial = start == 0;
        for judgment in inputs {
            self.insert(Step {
                judgment,
                rule: None,
                premises: vec![],
            })?
        }
        if initial {
            for c in program.values().filter(|c| c.body.is_empty()) {
                self.insert(Step {
                    judgment: c.head.clone(),
                    rule: Some(c.name.clone()),
                    premises: vec![],
                })?
            }
        }
        let mut fuel = FUEL;
        while start < self.steps.len() {
            let end = self.steps.len();
            for c in program.values().filter(|c| !c.body.is_empty()) {
                charge(&mut fuel, 1)?;
                if !c.body.iter().any(|r| {
                    self.index.get(r[0].text().unwrap()).is_some_and(|ids| {
                        ids.last().is_some_and(|&id| id >= start && ids[0] < end)
                    })
                }) {
                    continue;
                }
                self.join(c, start..end, &mut vec![], &Env::new(), &mut fuel)?;
            }
            start = end;
        }
        Ok(())
    }
    fn join(
        &mut self,
        c: &Clause,
        delta: std::ops::Range<usize>,
        ids: &mut Vec<usize>,
        env: &Env,
        fuel: &mut usize,
    ) -> Result<()> {
        let Some(p) = c.body.get(ids.len()) else {
            if ids.iter().any(|id| delta.contains(id)) {
                let judgment = instantiate(&c.head, env, &mut { MAX_ROW_SIZE })?;
                self.insert(Step {
                    judgment,
                    rule: Some(c.name.clone()),
                    premises: ids.clone(),
                })?
            }
            return Ok(());
        };
        let key = p[0].text()?;
        let count = self.index.get(key).map_or(0, Vec::len);
        for i in 0..count {
            charge(fuel, 1)?;
            let id = self.index[key][i];
            if id >= delta.end {
                break;
            }
            let mut next = env.clone();
            if unify(p, &self.steps[id].judgment, &mut next) {
                ids.push(id);
                self.join(c, delta.clone(), ids, &next, fuel)?;
                ids.pop();
            }
        }
        Ok(())
    }
}

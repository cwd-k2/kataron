//! The rule engine is independent of its source-language bindings.
mod dependencies;
pub(crate) use dependencies::key as predicate_key;
mod calls;
use kataron_logic as logic;
mod modules;
mod observations;
mod operators;
mod project;
mod source;
mod theory;
use crate::{
    extension, signature,
    syntax::Expr,
    types::{Judgment, Names, Ty},
};
pub use logic::{Clause, Row, Step, Term};
use logic::{Database, Program, Result};
pub(crate) use project::project;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const LIMIT: u64 = 1_048_576;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u32,
    rules: Vec<Clause>,
    #[serde(default)]
    goals: Vec<Row>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Proof {
    pub goal: Row,
    pub steps: Vec<Step>,
}

#[derive(Default, Clone)]
pub struct Rules {
    program: Program,
    operators: crate::types::reduction::Operators,
    base: Database,
    types: BTreeMap<String, Names>,
    goals: BTreeSet<Row>,
    needs: BTreeSet<String>,
    typed_targets: calls::TypedTargets,
    offsets: BTreeSet<usize>,
    unary_imports: BTreeSet<String>,
    emits: bool,
}
use crate::source::identifier;
impl Rules {
    /// Verify supplied derivations without running the solver.
    pub fn replay<'a>(sources: impl IntoIterator<Item = &'a [u8]>, proofs: &[Proof]) -> Result<()> {
        let theory = Self::compile(sources)?;
        if theory.goals.is_empty() {
            return Err("no proof goals in the supplied theory".into());
        }
        theory.verify(proofs)
    }
    pub fn parse<'a>(sources: impl IntoIterator<Item = &'a [u8]>) -> Result<Self> {
        Self::compile(sources)?.saturate()
    }
    fn compile<'a>(sources: impl IntoIterator<Item = &'a [u8]>) -> Result<Self> {
        let mut result = Self::default();
        let mut docs = BTreeMap::<String, crate::Document>::new();
        let mut size = 0;
        for bytes in sources {
            size += bytes.len();
            if size > LIMIT as usize {
                return Err("rule manifests exceed 1 MiB".into());
            }
            if !bytes.trim_ascii_start().starts_with(b"{") {
                let doc = crate::Document::new(
                    std::str::from_utf8(bytes)
                        .map_err(|_| "invalid rule source encoding")?
                        .to_owned(),
                );
                let pkg = extension::library(doc.root())
                    .or_else(|| {
                        doc.root()
                            .children()
                            .into_iter()
                            .find(|n| n.kind() == "package_statement")
                            .map(|n| n.get("name"))
                    })
                    .ok_or("invalid rule manifest or missing static package")?;
                if let Some(prior) = docs.get(pkg) {
                    if prior.text != doc.text {
                        return Err(format!("conflicting static module {pkg}"));
                    }
                } else {
                    docs.insert(pkg.to_owned(), doc);
                }
                continue;
            }
            let manifest: Manifest =
                serde_json::from_slice(bytes).map_err(|e| format!("invalid rule manifest: {e}"))?;
            if manifest.version != 2 {
                return Err("expected a static module or v2 rule cache".into());
            }
            result.extend(manifest.rules, manifest.goals)?;
        }
        result.modules(docs)?;
        operators::validate_results(&result.operators, &result.program)?;
        Ok(result)
    }
    fn extend(
        &mut self,
        clauses: impl IntoIterator<Item = Clause>,
        goals: impl IntoIterator<Item = Row>,
    ) -> Result<()> {
        for c in clauses {
            // The same module may arrive via --rules and the source tree.
            // A repeated identity is idempotent only for the very same clause.
            if let Some(old) = self.program.get(&c.name) {
                if old != &c {
                    return Err(format!("conflicting rule {}", c.name));
                }
                continue;
            }
            theory::validate(&c)?;
            if c.head[0].text()? == "operator" {
                return Err("define static functions with def".into());
            }
            if matches!(
                c.head[0].text()?,
                "callback_effect"
                    | "callback_row"
                    | "declaration"
                    | "use"
                    | "imported"
                    | "arg"
                    | "pairs"
                    | "call"
                    | "class_call"
                    | "literal"
                    | "integer"
                    | "type"
                    | "arity"
            ) {
                return Err("cannot assert a source observation".into());
            }
            let expected = match c.head[0].text()? {
                "emits" => {
                    self.emits = true;
                    Some(1)
                }
                "effect" => {
                    if !c.body.is_empty()
                        || !matches!(c.head.get(1),Some(Term::Atom(s)) if identifier(s) && s.starts_with(|c:char|c.is_ascii_uppercase()))
                    {
                        return Err("effect requires one uppercase label in a fact".into());
                    }
                    Some(1)
                }
                "unary_import" => {
                    let [_, module, name] = c.head.as_slice() else {
                        return Err("expected unary_import(module, name)".into());
                    };
                    if !c.body.is_empty()
                        || !crate::source::module_name(module.text()?)
                        || !identifier(name.text()?)
                    {
                        return Err(
                            "unary_import requires a literal module and symbol in a fact".into(),
                        );
                    }
                    self.unary_imports
                        .insert(crate::source::qualify(module.text()?, name.text()?));
                    Some(2)
                }
                "result" | "reject" => Some(1),
                "signature" | "fallback" => Some(2),
                "alias" => Some(3),
                "define" => Some(5),
                "parameter" => Some(6),
                "recognize" => Some(0),
                _ => None,
            };
            if expected.is_some_and(|n| n + 1 != c.head.len()) {
                return Err(format!("invalid conclusion arity in {}", c.name));
            }
            self.typed_targets.register(&c);
            for input in &c.body {
                if input[0].text()? == "pairs" {
                    let offset = input
                        .get(1)
                        .ok_or("missing pairs offset")?
                        .text()?
                        .parse::<usize>()
                        .map_err(|_| "expected a fixed pairs offset")?;
                    self.offsets.insert(offset);
                }
                self.needs.insert(input[0].text()?.into());
            }
            self.program.insert(c.name.clone(), c);
        }
        for goal in goals {
            logic::ground(&goal)?;
            if crate::signature::contract::reserved_relation(goal[0].text()?) {
                return Err(
                    "use auto_prove() in a source declaration for a reserved judgment".into(),
                );
            }
            self.goals.insert(goal);
        }
        Ok(())
    }
    // A solved database is reusable only for new observations against the
    // same program. Adding a rule also requires revisiting existing facts.
    fn rebuild_database(&mut self) -> Result<()> {
        let mut db = Database::default();
        db.solve(&self.program, vec![])?;
        db.validate(&self.program, &BTreeSet::new())?;
        self.base = db;
        Ok(())
    }

    fn saturate(self) -> Result<Self> {
        let mut result = self;
        result.rebuild_database()?;
        result.types.clear();
        for goal in &result.goals {
            if !result.base.contains(goal) {
                result.query(goal, vec![], None)?;
            }
        }
        for row in result.base.rows("alias") {
            let [module, name, expr] = row else {
                return Err("expected alias(module, name, type)".into());
            };
            let name = name.text()?;
            let ty = signature::contract::value(expr.text()?, &Names::new(), &[])?;
            if !extension::valid_name(name) || ty == Ty::Void {
                return Err(format!("invalid type rule {name}"));
            }
            if result
                .types
                .entry(module.text()?.into())
                .or_default()
                .insert(name.into(), ty.into())
                .is_some()
            {
                return Err(format!("conflicting type rule {name}"));
            }
        }
        Ok(result)
    }
    pub fn proofs(&self) -> Result<Vec<Proof>> {
        let mut proofs = Vec::new();
        let mut remaining = 16 * 1024 * 1024 - 3; // brackets and final newline
        for goal in &self.goals {
            let proof = Proof {
                goal: goal.clone(),
                steps: self.query(goal, vec![], None)?,
            };
            // Each goal has a standalone certificate. Bound duplication when
            // many goals share the same large derivation.
            let bytes = serde_json::to_vec(&proof).map_err(|e| e.to_string())?.len();
            remaining = usize::checked_sub(remaining, bytes + usize::from(!proofs.is_empty()))
                .ok_or("proof export exceeds 16 MiB")?;
            proofs.push(proof);
        }
        self.verify(&proofs)?;
        Ok(proofs)
    }
    pub fn verify(&self, proofs: &[Proof]) -> Result<()> {
        let mut pending = self.goals.clone();
        for p in proofs {
            if !pending.remove(&p.goal) {
                return Err("unexpected or duplicate goal".into());
            }
            self.query(&p.goal, vec![], Some(&p.steps))?;
        }
        if !pending.is_empty() {
            return Err("missing proof".into());
        }
        Ok(())
    }
    /// One fresh query per predicate. Only the declared assumptions and
    /// demand enter this context, never facts from an unrelated call.
    pub(crate) fn witness(
        &self,
        name: &str,
        args: &[Ty],
        given: &[Judgment],
        proof: Option<&[Step]>,
    ) -> Result<Vec<Step>> {
        let row = |n: &str, ts: &[Ty]| {
            std::iter::once(Term::from(n))
                .chain(ts.iter().map(calls::encode))
                .collect::<Row>()
        };
        let goal = row(name, args);
        let mut inputs = vec![];
        for j in given {
            if let Judgment::Predicate(n, ts) = j {
                inputs.push(row(n, ts));
            }
        }
        self.query(&goal, inputs, proof)
    }
    fn query(&self, goal: &Row, mut inputs: Vec<Row>, proof: Option<&[Step]>) -> Result<Vec<Step>> {
        if goal[0]
            .text()?
            .starts_with(|c: char| c.is_ascii_uppercase())
        {
            inputs.push(vec!["want".into(), Term::List(goal.clone())]);
        }
        if let Some(steps) = proof {
            logic::replay(&self.program, &inputs.into_iter().collect(), steps, goal)?;
            Ok(steps.to_vec())
        } else if self.base.contains(goal) || inputs.is_empty() {
            self.base.proof(goal)
        } else {
            self.evaluate(inputs)?.proof(goal)
        }
    }
    fn evaluate(&self, inputs: Vec<Row>) -> Result<Database> {
        let mut db = self.base.clone();
        let facts = inputs.iter().cloned().collect::<BTreeSet<_>>();
        db.solve(&self.program, inputs)?;
        // The checker consumes only answers supported by a derivation from
        // the current observations. Local facts cannot prove a global goal.
        db.validate(&self.program, &facts)?;
        Ok(db)
    }
    pub(crate) fn same_imports(&self, other: &Self) -> bool {
        self.types == other.types
    }
    pub(crate) fn imports(
        &self,
        root: Expr<'_>,
        package: &str,
        names: &mut Names,
        out: &mut crate::Report,
    ) {
        for n in crate::extension::uses(root, package) {
            let Some(types) = self.types.get(n.get("module")) else {
                continue;
            };
            for (key, span) in crate::extension::import_list(n).into_iter().flatten() {
                if let Some(t) = types.get(key)
                    && names.insert(key.into(), t.clone()).is_some()
                {
                    out.emit(span, "DuplicateDefinition", format!("duplicate type {key}"));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;

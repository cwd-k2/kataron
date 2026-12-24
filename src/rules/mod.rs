//! The rule engine is independent of its source-language bindings.
mod calls;
mod logic;
mod project;
mod source;
use crate::{
    extension, signature,
    syntax::Expr,
    types::{Judgment, Names, Ty},
};
pub use logic::{Clause, Row, Step, Term};
use logic::{Database, Program, Result};
pub(crate) use project::project;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::Path,
};

pub const MANIFEST: &str = "kataron.rules.json";
const LIMIT: u64 = 1_048_576;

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
    base: Database,
    types: BTreeMap<String, Names>,
    goals: BTreeSet<Row>,
    needs: BTreeSet<String>,
    offsets: BTreeSet<usize>,
    emits: bool,
}
pub(crate) fn identifier(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}
impl Rules {
    pub fn load(path: &Path) -> Result<Self> {
        Self::from_files(&[path])
    }
    pub fn from_files(paths: &[&Path]) -> Result<Self> {
        Self::from_paths(paths)?.saturate()
    }
    pub fn verify_files(paths: &[&Path], proofs: &[Proof]) -> Result<()> {
        // No invocation of the solver. Only the supplied derivations are replayed.
        let theory = Self::from_paths(paths)?;
        if theory.goals.is_empty() {
            return Err("no proof goals in the supplied theory".into());
        }
        theory.verify(proofs)
    }
    fn from_paths(paths: &[&Path]) -> Result<Self> {
        let mut sources = vec![];
        let mut total = 0;
        for path in paths {
            if !path.is_file() {
                return Err(format!(
                    "{}: expected a regular rule manifest",
                    path.display()
                ));
            }
            let mut bytes = Vec::new();
            fs::File::open(path)
                .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut bytes))
                .map_err(|e| format!("{}: {e}", path.display()))?;
            total += bytes.len();
            if total > LIMIT as usize {
                return Err("rule manifests exceed 1 MiB".into());
            }
            sources.push(bytes);
        }
        Self::compile(sources.iter().map(Vec::as_slice))
    }
    pub fn parse<'a>(sources: impl IntoIterator<Item = &'a [u8]>) -> Result<Self> {
        Self::compile(sources)?.saturate()
    }
    fn compile<'a>(sources: impl IntoIterator<Item = &'a [u8]>) -> Result<Self> {
        let mut result = Self::default();
        let mut size = 0;
        for bytes in sources {
            size += bytes.len();
            if size > LIMIT as usize {
                return Err("rule manifests exceed 1 MiB".into());
            }
            let manifest: Manifest =
                serde_json::from_slice(bytes).map_err(|e| format!("invalid rule manifest: {e}"))?;
            if manifest.version != 2 {
                return Err("expected v2 rules, regenerate the manifest with Perl".into());
            }
            result.extend(manifest)?;
        }
        Ok(result)
    }
    fn extend(&mut self, manifest: Manifest) -> Result<()> {
        for c in manifest.rules {
            c.validate()?;
            if c.head[0].text()? == "<:" {
                return Err("structural subtyping is reserved".into());
            }
            if matches!(
                c.head[0].text()?,
                "callback_effect"
                    | "callback_row"
                    | "declaration"
                    | "use"
                    | "arg"
                    | "pairs"
                    | "call"
                    | "literal"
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
            if let Some(old) = self.program.get(&c.name) {
                if old != &c {
                    return Err(format!("conflicting rule {}", c.name));
                }
            } else {
                self.program.insert(c.name.clone(), c);
            }
        }
        for goal in manifest.goals {
            logic::ground(&goal)?;
            if goal[0].text()? == "<:" {
                return Err("use prove for structural subtyping".into());
            }
            self.goals.insert(goal);
        }
        Ok(())
    }
    fn saturate(self) -> Result<Self> {
        let mut result = self;
        result.base.solve(&result.program, vec![])?;
        result.base.validate(&result.program, &BTreeSet::new())?;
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
            let ty = signature::value(expr.text()?, &Names::new())?;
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
    pub(crate) fn generated(&self, pkg: &str, names: &mut Names) {
        if let Some(generated) = self.types.get(pkg) {
            for (name, ty) in generated {
                names.entry(name.clone()).or_insert_with(|| ty.clone());
            }
        }
    }
    pub(crate) fn imports(&self, root: Expr<'_>, names: &mut Names, out: &mut crate::Report) {
        for n in root
            .children()
            .into_iter()
            .filter(|n| n.kind() == "use_statement")
        {
            let Some(types) = self.types.get(n.get("module")) else {
                continue;
            };
            let Some(list) = n.child("quoted_word_list") else {
                continue;
            };
            for key in list.get("content").split_whitespace() {
                if let Some(t) = types.get(key) {
                    if names.insert(key.into(), t.clone()).is_some() {
                        out.emit(
                            list.span(),
                            "DuplicateDefinition",
                            format!("duplicate type {key}"),
                        );
                    }
                }
            }
        }
    }
}

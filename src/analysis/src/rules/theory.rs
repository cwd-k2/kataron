//! Proof environments are projected from resolved package bindings. They
//! are never installed as providers or used to infer calls and writes.
use super::*;
use crate::types::reduction::Value;

pub(super) fn predicate(c: &Clause) -> bool {
    matches!(c.head.first(), Some(Term::Atom(name)) if name.starts_with(|ch:char| ch.is_ascii_uppercase()))
}

pub(super) fn validate(c: &Clause) -> Result<()> {
    c.validate()?;
    if crate::signature::contract::reserved_relation(c.head[0].text()?) {
        return Err(format!("reserved judgment {}", c.head[0].text()?));
    }
    Ok(())
}

impl Rules {
    /// Only unqualified bindings are selected. Every exported name is also
    /// available for qualified lookup, including names omitted from qw(...).
    pub(crate) fn proof_environments<'a>(
        &self,
        packages: &'a BTreeMap<String, Names>,
        reads: &mut BTreeSet<String>,
    ) -> Result<BTreeMap<&'a str, Self>> {
        let mut environments = BTreeMap::new();
        for (pkg, names) in packages {
            let mut clauses = vec![];
            for (name, def) in names {
                if name.contains("::") {
                    continue;
                }
                let Some(Value::Rule { clause: c, .. }) = def.body.as_constant() else {
                    continue;
                };
                if !predicate(c) || self.program.get(&c.name) == Some(c) {
                    continue;
                }
                for premise in &c.body {
                    reads.insert(predicate_key(premise[0].text()?));
                }
                clauses.push(c.clone());
            }
            if clauses.is_empty() {
                continue;
            }
            let mut local = Self {
                program: self.program.clone(),
                ..Self::default()
            };
            local.extend(clauses, vec![])?;
            local.rebuild_database()?;
            environments.insert(pkg.as_str(), local);
        }
        Ok(environments)
    }
}

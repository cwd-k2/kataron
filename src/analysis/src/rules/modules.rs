//! Static rule terms enter the same validator and proof database as cached
//! clauses. Embedded providers require an explicit import. No filesystem IO.
use super::*;
use crate::{
    Document, index,
    syntax::literal_rules::{self, Literal},
    types::Static,
};

fn term(lit: Literal<'_>) -> Term {
    match lit {
        Literal::Atom(s) => s.into(),
        Literal::List(items) => Term::List(items.into_iter().map(term).collect()),
    }
}
pub(crate) fn declaration(name: &str, rhs: &str, goal: bool) -> Result<Static> {
    let literal = literal_rules::parse(name, rhs, goal)?;
    let mut rows = literal
        .rows
        .into_iter()
        .map(|r| r.into_iter().map(term).collect::<Row>());
    let head = rows.next().ok_or("missing rule head")?;
    if goal {
        logic::ground(&head)?;
        Ok(Static::Goal(head))
    } else {
        let c = Clause {
            name: literal.label.to_owned(),
            head,
            body: rows.collect(),
        };
        c.validate()?;
        Ok(Static::Rule(c))
    }
}

fn imports(doc: &Document) -> impl Iterator<Item = (&'static str, &'static str)> + '_ {
    doc.root()
        .children()
        .into_iter()
        .filter(|n| n.kind() == "use_statement")
        .filter_map(|n| {
            kataron_models::RULE_PROVIDERS
                .iter()
                .copied()
                .find(|(pkg, _)| *pkg == n.get("module"))
        })
}

impl Rules {
    pub(super) fn modules(&mut self, mut docs: BTreeMap<String, Document>) -> Result<()> {
        let mut queue = docs.values().flat_map(imports).collect::<Vec<_>>();
        while let Some((pkg, source)) = queue.pop() {
            if docs.contains_key(pkg) {
                continue;
            }
            let doc = Document::new(source.into());
            queue.extend(imports(&doc));
            docs.insert(pkg.to_owned(), doc);
        }
        if docs.is_empty() {
            return Ok(());
        }
        for (pkg, doc) in &docs {
            let report = crate::extension::validate_interface(doc);
            if let Some(issue) = report.issues().first() {
                return Err(format!("{pkg}: {}", issue.message));
            }
            for n in doc.root().children() {
                match n.kind() {
                    "package_statement" | "comment" | "pod" | "use_version_statement" => (),
                    "use_statement"
                        if docs.contains_key(n.get("module"))
                            || crate::extension::STANDARD
                                .modules
                                .contains_key(n.get("module")) => {}
                    "expression_statement"
                        if n.declaration()
                            && n.contracts()
                                .and_then(|c| c.terms.get(&n.span().start))
                                .is_some_and(|(_, s, _)| s.starts_with("def"))
                            || extension::export_list(n).is_some() => {}
                    _ => {
                        return Err(format!(
                            "unexpected provider statement in {pkg}: {}",
                            n.text()
                        ));
                    }
                }
            }
        }
        let mut libs = extension::Libraries::from_docs(&docs);
        let mut reports = crate::Reports::new();
        let mut bindings = BTreeMap::new();
        extension::populate(&mut libs, docs.iter(), self, &mut reports, &mut bindings);
        for pkg in docs.keys() {
            if let Some(issue) = reports.get(pkg).and_then(|r| r.issues().first()) {
                return Err(format!("{pkg}: {}", issue.message));
            }
            let bound = bindings
                .get(pkg)
                .ok_or_else(|| format!("unresolved or cyclic rule module {pkg}"))?;
            self.attach(bound)?;
        }
        Ok(())
    }

    pub(super) fn attach(&mut self, bound: &index::Bindings<'_>) -> Result<()> {
        let mut manifest = Manifest {
            version: 2,
            rules: vec![],
            goals: vec![],
        };
        for (pkg, name, _, v) in bound.static_terms() {
            match v {
                Static::Rule(c) => manifest.rules.push(c.clone()),
                Static::Goal(g) => manifest.goals.push(g.clone()),
                Static::Function(f) => {
                    let id = format!("{pkg}::{name}");
                    if crate::prelude::OPERATORS.contains_key(&id) {
                        return Err(format!("reserved standard operator {id}"));
                    }
                    if let Some(old) = self.operators.insert(id.clone(), f.clone())
                        && old != *f
                    {
                        return Err(format!("conflicting static operator {id}"));
                    }
                }
                _ => (),
            }
        }
        self.extend(manifest)
    }

    pub(super) fn provider_imports(
        docs: &BTreeMap<String, Document>,
    ) -> BTreeMap<String, Document> {
        let imports = docs.values().flat_map(imports).collect::<BTreeMap<_, _>>();
        imports
            .into_iter()
            .map(|(pkg, s)| (pkg.to_owned(), Document::new(s.into())))
            .collect()
    }
}

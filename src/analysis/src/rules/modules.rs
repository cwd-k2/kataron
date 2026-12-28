//! Static rule terms enter the same validator and proof database as cached
//! clauses. Embedded providers require an explicit import. No filesystem IO.
use super::*;
use crate::{Document, index, types::reduction::Value};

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

pub(super) enum Registration {
    Provider,
    Source,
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
            self.attach(bound, Registration::Provider)
                .map_err(|(_, error)| format!("{pkg}: {error}"))?;
        }
        Ok(())
    }

    pub(super) fn attach(
        &mut self,
        bound: &index::Bindings<'_>,
        registration: Registration,
    ) -> std::result::Result<(), (crate::Span, String)> {
        // Explicit rule bundles are global. Source libraries with export
        // lists expose proof predicates through their ordinary bindings.
        let mut libraries = BTreeSet::new();
        if matches!(registration, Registration::Source) {
            libraries.extend(bound.libraries());
        }
        for (pkg, name, span, v) in bound.constants() {
            let result = match v {
                // An alias must not promote a selected rule to a global assumption.
                Value::Rule { owner, .. } if owner.as_deref() != Some(pkg) => continue,
                Value::Rule { clause, .. }
                    if libraries.contains(pkg) && theory::predicate(clause) =>
                {
                    theory::validate(clause)
                }
                Value::Rule { clause, .. } => self.extend([clause.clone()], []),
                Value::Goal(g) => self.extend([], [g.clone()]),
                Value::Function(f) => {
                    let id = crate::source::qualify(pkg, name);
                    if let Some(standard) = crate::prelude::OPERATORS.get(&id) {
                        if standard != f {
                            return Err((span.clone(), format!("reserved standard operator {id}")));
                        }
                        continue;
                    }
                    if let Some(old) = self.operators.insert(id.clone(), f.clone())
                        && old != *f
                    {
                        return Err((span.clone(), format!("conflicting static operator {id}")));
                    }
                    continue;
                }
                _ => continue,
            };
            result.map_err(|e| (span.clone(), e))?;
        }
        Ok(())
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

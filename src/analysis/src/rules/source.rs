//! Compile declarative providers without executing Perl. Clauses from
//! manifests and the current source snapshot share validation and replay.
use super::{Clause, Result, Rules, Term, calls};
use crate::{
    Document, Reports, index, signature,
    types::{Ty, reduction::Value},
};
use std::collections::BTreeMap;

fn pattern(t: &Ty, bound: &mut bool) -> Result<Term> {
    use Ty::*;
    match t {
        Var(v) => {
            *bound = true;
            Ok(Term::Atom(format!("?{v}")))
        }
        Tuple(xs) | TupleRef(xs) => {
            let mut items = vec![if matches!(t, Tuple(_)) {
                "tuple".into()
            } else {
                "tupleRef".into()
            }];
            for x in xs {
                items.push(pattern(x, bound)?)
            }
            Ok(Term::List(items))
        }
        Generic(name, args) => {
            let mut items = vec!["instance".into(), name.as_str().into()];
            for a in args {
                items.push(pattern(a, bound)?)
            }
            Ok(Term::List(items))
        }
        Named(_) | Object(_) => Ok(calls::encode(t)),
        Union(xs) => {
            let mut terms = vec!["union".into()];
            for x in xs {
                terms.push(pattern(x, bound)?)
            }
            Ok(Term::List(terms))
        }
        Array(t) => Ok(Term::List(vec!["array".into(), pattern(t, bound)?])),
        Hash(t) => Ok(Term::List(vec!["hash".into(), pattern(t, bound)?])),
        EffectSet(e) if e.has_products() => Err("non-atomic effect in instance".into()),
        EffectSet(e) if e.labels.is_empty() && e.vars.len() == 1 => {
            *bound = true;
            Ok(Term::List(vec![
                "effects".into(),
                Term::Atom(format!("?!{}", e.vars.first().unwrap())),
            ]))
        }
        EffectSet(e) if e.vars.is_empty() => Ok(calls::encode(t)),
        Any | Never | Undef | Int | Num | Str | Bool => Ok(calls::encode(t)),
        _ => Err("use a provider rule for a complex impl pattern".into()),
    }
}

fn clauses(pkg: &str, text: &str, instance: Vec<(String, Vec<Ty>)>) -> Result<Vec<Clause>> {
    let mut bound = false;
    let mut rows = vec![];
    for (name, args) in instance {
        let mut row = vec![Term::Atom(name)];
        for arg in args {
            row.push(pattern(&arg, &mut bound)?);
        }
        rows.push(row);
    }
    let head = rows.remove(0);
    let mut clauses = vec![];
    if bound || !rows.is_empty() {
        let want = vec!["want".into(), Term::List(head.clone())];
        for (i, row) in rows.iter().enumerate() {
            clauses.push(Clause {
                name: format!("{pkg}::request {i} {text}"),
                head: vec!["want".into(), Term::List(row.clone())],
                body: vec![want.clone()],
            });
        }
        rows.insert(0, want);
    }
    clauses.push(Clause {
        name: format!("{pkg}::{text}"),
        head,
        body: rows,
    });
    Ok(clauses)
}

fn implementation(
    pkg: &str,
    text: &str,
    h: &crate::syntax::Header,
    names: &crate::types::Names,
) -> Result<Vec<Clause>> {
    let (lhs, body) = text
        .strip_prefix("impl")
        .unwrap()
        .split_once('=')
        .ok_or("missing =")?;
    let (_, vars, target) = crate::index::contract::head(lhs, h)?;
    let mut premises = h.premises.clone();
    let rest = body
        .trim()
        .strip_prefix("axiom()")
        .ok_or("expected axiom()")?
        .trim();
    if !rest.is_empty() {
        premises.push(
            rest.strip_prefix("where")
                .ok_or("expected where")?
                .trim()
                .into(),
        )
    }
    let mut rows = vec![];
    for (i, part) in std::iter::once(target)
        .chain(premises.iter().map(String::as_str))
        .enumerate()
    {
        let goals = signature::contract::goals(part, names, &vars)?;
        if i == 0 && goals.len() != 1 {
            return Err("expected one conclusion".into());
        }
        for g in goals {
            let crate::types::Judgment::Predicate(n, args) = g else {
                return Err("impl requires an open predicate".into());
            };
            rows.push((n, args));
        }
    }
    clauses(pkg, text, rows)
}
impl Rules {
    pub(crate) fn with_source(
        &self,
        docs: &BTreeMap<String, Document>,
        reports: &mut Reports,
        bindings: &BTreeMap<String, index::Bindings<'_>>,
    ) -> Option<Self> {
        let mut rules = None;
        let mut last = None;

        let providers = Self::provider_imports(docs);
        if let Some((path, span)) = bindings
            .iter()
            .find_map(|(path, b)| {
                b.constants()
                    .find(|(_, _, _, t)| matches!(t, Value::Rule { .. } | Value::Goal(_)))
                    .map(|(_, _, span, _)| (path, span.clone()))
            })
            .or_else(|| (!providers.is_empty()).then(|| (docs.first_key_value().unwrap().0, 0..0)))
        {
            let mut local = self.clone();
            if let Err(error) = local.modules(providers) {
                reports
                    .entry(path.clone())
                    .or_default()
                    .emit(span, "InvalidRule", error);
                return None;
            }
            for (file, bound) in bindings {
                if let Err((at, error)) = local.attach(bound, super::modules::Registration::Source)
                {
                    reports
                        .entry(file.clone())
                        .or_default()
                        .emit(at, "InvalidRule", error);
                    return None;
                }
            }
            rules = Some(local);
            last = Some((path, span));
        }
        for (path, doc) in docs {
            if let Some(contracts) = doc.root().contracts() {
                for (span, text, h) in contracts.terms.values() {
                    if text.starts_with("impl")
                        && text
                            .split_once('=')
                            .is_some_and(|(_, s)| s.trim().starts_with("axiom()"))
                    {
                        if text.contains('$') {
                            continue;
                        }
                        let pkg = doc.package_at(span.start);
                        let Some(names) = bindings[path].packages.get(pkg) else {
                            reports.entry(path.clone()).or_default().emit(
                                span.clone(),
                                "InvalidRule",
                                format!("unknown package {pkg}"),
                            );
                            continue;
                        };
                        match implementation(pkg, text, h, names).and_then(|clauses| {
                            rules
                                .get_or_insert_with(|| self.clone())
                                .extend(clauses, vec![])
                        }) {
                            Ok(()) => last = Some((path, span.clone())),
                            Err(e) => reports.entry(path.clone()).or_default().emit(
                                span.clone(),
                                "InvalidRule",
                                e,
                            ),
                        }
                    }
                }
            }
        }
        let (path, span) = last?;
        let rules = rules?;
        if let Err(error) = super::operators::validate_results(&rules.operators, &rules.program) {
            reports
                .entry(path.clone())
                .or_default()
                .emit(span, "InvalidRule", error);
            return None;
        }
        rules
            .saturate()
            .map_err(|e| {
                reports
                    .entry(path.clone())
                    .or_default()
                    .emit(span, "InvalidRule", e)
            })
            .ok()
    }
}

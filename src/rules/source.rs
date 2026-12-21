//! Compile declarative providers without executing Perl. Clauses from
//! manifests and the current source snapshot share validation and replay.
use super::{Clause, Manifest, Result, Row, Rules, Term, calls, identifier};
use crate::{Document, Reports, extension, signature, types::Ty};
use std::collections::BTreeMap;

fn pattern(t: &Ty, bound: &mut bool) -> Result<Term> {
    use Ty::*;
    match t {
        Var(v) => {
            *bound = true;
            Ok(Term::Atom(format!("?{v}")))
        }
        Array(t) => Ok(Term::List(vec!["array".into(), pattern(t, bound)?])),
        Hash(t) => Ok(Term::List(vec!["hash".into(), pattern(t, bound)?])),
        EffectSet(e) if e.labels.is_empty() && e.vars.len() == 1 => {
            *bound = true;
            Ok(Term::List(vec![
                "effects".into(),
                Term::Atom(format!("?!{}", e.vars.first().unwrap())),
            ]))
        }
        EffectSet(e) if e.vars.is_empty() => Ok(calls::encode(t)),
        Any | Never | Undef | Int | Num | Str | Bool => Ok(calls::encode(t)),
        _ => Err("use rule for a complex instance pattern".into()),
    }
}

fn instance(text: &str) -> Result<Vec<Clause>> {
    let mut bound = false;
    let mut rows = vec![];
    for (name, args) in signature::instance(text)? {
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
                name: format!("request {i} {text}"),
                head: vec!["want".into(), Term::List(row.clone())],
                body: vec![want.clone()],
            });
        }
        rows.insert(0, want);
    }
    clauses.push(Clause {
        name: format!("instance {text}"),
        head,
        body: rows,
    });
    Ok(clauses)
}

fn eat(s: &mut &str, t: &str) -> bool {
    if let Some(rest) = s.trim_start().strip_prefix(t) {
        *s = rest.trim_start();
        true
    } else {
        false
    }
}
fn term(s: &mut &str, depth: u8) -> Result<Term> {
    if depth > 24 {
        return Err("term depth limit".into());
    }
    let end = s
        .find(|c: char| !(c.is_ascii_alphanumeric() || "_:?".contains(c)))
        .unwrap_or(s.len());
    let (name, rest) = s.split_at(end);
    if name.is_empty()
        || !(name.trim_start_matches('?').split("::").all(identifier) && !name.starts_with("??")
            || name.bytes().all(|c| c.is_ascii_digit()))
    {
        return Err("expected term".into());
    }
    *s = rest.trim_start();
    if !eat(s, "(") {
        return Ok(name.into());
    }
    let mut list = vec![name.into()];
    if !eat(s, ")") {
        loop {
            list.push(term(s, depth + 1)?);
            if eat(s, ")") {
                break;
            }
            if !eat(s, ",") {
                return Err("expected comma or )".into());
            }
        }
    }
    Ok(Term::List(list))
}
fn row(s: &mut &str) -> Result<Row> {
    match term(s, 0)? {
        Term::List(r) => Ok(r),
        _ => Err("expected relation(arguments)".into()),
    }
}
fn parse(kind: &str, text: &str) -> Result<Manifest> {
    let mut manifest = Manifest {
        version: 2,
        rules: vec![],
        goals: vec![],
    };
    match kind {
        "effect" => {
            for label in text.split(',').map(str::trim) {
                manifest.rules.push(Clause {
                    name: format!("effect {label}"),
                    head: vec!["effect".into(), label.into()],
                    body: vec![],
                });
            }
        }
        "instance" => manifest.rules = instance(text)?,
        "goal" => {
            let mut s = text;
            manifest.goals.push(row(&mut s)?);
            if !s.is_empty() {
                return Err("unexpected goal input".into());
            }
        }
        _ => {
            let (name, args) = text
                .split_once('=')
                .ok_or("expected clause name = judgment")?;
            let name = name.trim();
            if !identifier(name) || !name.as_bytes()[0].is_ascii_uppercase() {
                return Err("invalid clause name".into());
            }
            let mut s = args.trim();
            let head = row(&mut s)?;
            let mut body = vec![];
            if kind == "rule" && eat(&mut s, "where ") {
                loop {
                    body.push(row(&mut s)?);
                    if !eat(&mut s, ",") {
                        break;
                    }
                }
            }
            if !s.is_empty() {
                return Err("unexpected clause input".into());
            }
            manifest.rules.push(Clause {
                name: name.to_owned(),
                head,
                body,
            });
        }
    }
    Ok(manifest)
}

impl Rules {
    pub(crate) fn with_source(
        &self,
        docs: &BTreeMap<String, Document>,
        reports: &mut Reports,
    ) -> Option<Self> {
        let mut rules = None;
        let mut last = None;
        for (path, doc) in docs {
            for stmt in
                doc.root().declaration_candidates().into_iter().filter(|n| {
                    n.declaration() && !n.computed() && n.kind() == "expression_statement"
                })
            {
                let Some(call) = stmt.first() else { continue };
                let kind = call.get("function");
                if !matches!(kind, "effect" | "instance" | "fact" | "rule" | "goal") {
                    continue;
                }
                let result = call
                    .field("arguments")
                    .and_then(extension::literal)
                    .ok_or_else(|| "expected declaration body".to_string())
                    .and_then(|s| parse(kind, &s.split_whitespace().collect::<Vec<_>>().join(" ")))
                    .and_then(|m| rules.get_or_insert_with(|| self.clone()).extend(m));
                let report = reports.entry(path.clone()).or_default();
                if let Err(e) = result {
                    report.emit(call.span(), "InvalidRule", e);
                    return None;
                }
                last = Some((path, call.span()));
            }
        }
        let (path, span) = last?;
        let mut rules = rules?;
        rules.base = Default::default();
        rules.types.clear();
        rules
            .saturate()
            .map_err(|e| reports.get_mut(path).unwrap().emit(span, "InvalidRule", e))
            .ok()
    }
}

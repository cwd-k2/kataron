use super::*;
use crate::types::{Static as Term, Ty, reduction::Value};
use crate::{Span, Symbol, signature::contract::*, syntax::Header, types::Effects};

fn split_name(raw: &str) -> (&str, &str) {
    let end = raw
        .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .unwrap_or(raw.len());
    (&raw[..end], raw[end..].trim_start())
}

// Generic proof and effect binders belong to the surrounding contract.
// Value groups (including nested classifications) stay intact for def.
pub(crate) fn definition_head<'a>(
    raw: &'a str,
    h: &Header,
) -> Result<(&'a str, Vec<String>, &'a str), String> {
    head(raw, h).or_else(|error| {
        let (name, rest) = split_name(raw);
        if h.binders.is_empty() && rest.starts_with('<') && value_group(rest) {
            Ok((name, vec![], rest))
        } else {
            Err(error)
        }
    })
}

pub fn head<'a>(raw: &'a str, h: &Header) -> Result<(&'a str, Vec<String>, &'a str), String> {
    let mut groups = h.binders.clone();
    let (name, mut rest) = split_name(raw);
    if let Some(args) = rest.strip_prefix('<') {
        let close = args
            .match_indices('>')
            .find(|(i, _)| !args[..*i].ends_with('-'))
            .ok_or("missing > in declaration")?
            .0;
        let (binders, tail) = (&args[..close], &args[close + 1..]);
        groups.push(binders.into());
        rest = tail.trim_start();
    }
    Ok((name, parameters(&groups)?, rest))
}

pub(super) enum Site<'a> {
    Package(&'a str),
    Local(super::lexical::Frame<'a>),
}

impl Site<'_> {
    // Only the first binding of a fresh rule chooses its identity. Imports,
    // re-exports and applications returning a bound rule preserve it.
    fn bind(&self, name: &str, mut value: Value) -> Result<Ty, String> {
        match (self, &mut value) {
            (Self::Local(_), Value::Rule { .. } | Value::Goal(_)) => {
                return Err("expected an unconditional module-level rule binding".into());
            }
            (Self::Package(pkg), Value::Rule { clause, owner }) if owner.is_none() => {
                if clause.name.is_empty() {
                    clause.name = crate::source::qualify(pkg, name);
                } else if clause
                    .name
                    .split_once("::")
                    .is_some_and(|(prefix, _)| crate::source::identifier(prefix))
                {
                    return Err("qualified rule names are reserved for package bindings".into());
                }
                clause.validate()?;
                *owner = Some((*pkg).to_owned());
            }
            _ => (),
        }
        Ok(match value {
            Value::Int(None) => return Err("integer overflow or undefined operation".into()),
            Value::Type(t) => t,
            Value::Effect(e) => EffectSet(e),
            v => Ty::constant(v),
        })
    }
}

pub(super) fn collect(
    path: &str,
    binding: Site<'_>,
    span: &Span,
    text: &str,
    h: &Header,
    names: &mut Names,
    out: &mut Report,
) -> Result<(), String> {
    let local = match &binding {
        Site::Package(_) => None,
        Site::Local(frame) => Some(frame),
    };
    let (lhs, rhs) = if let Some(at) = h.body {
        text.split_at(at)
    } else {
        text.split_once('=').ok_or("expected =")?
    };
    let rhs = rhs.trim();
    if let Some(target) = lhs.strip_prefix("impl") {
        if rhs.starts_with("axiom()") {
            return Ok(());
        }
        let (_, vars, target) = head(target, h)?;
        let target = target.trim();
        if let Ok(expected) = value(target, names, &vars) {
            dictionary(rhs, &expected, names, &vars)?;
            if vars.iter().any(|param| !expected.mentions(param)) {
                return Err("dictionary parameter missing from head".into());
            }
            let mut requires = vec![];
            for premise in &h.premises {
                requires.extend(goals(premise, names, &vars)?)
            }
            let key = super::dictionary_key(&expected);
            out.static_heads.insert(span.start, key.clone());
            if super::dictionary::overlap(names, &expected, &vars) || names.contains_key(&key) {
                out.emit(
                    span.clone(),
                    "OverlappingImpl",
                    format!("multiple dictionaries for {target}"),
                );
            } else {
                names.insert(
                    key,
                    Definition::new(vars, Static(Box::new(Term::Dictionary(expected))), requires),
                );
            }
        } else if let Some((name, arg)) = target.strip_suffix(')').and_then(|s| s.split_once('(')) {
            let Some(Static(s)) = names.get(name).map(|d| &d.body) else {
                return Err("unknown value predicate".into());
            };
            let Term::Predicate(domain, p) = s.as_ref() else {
                return Err("expected a value predicate".into());
            };
            if rhs != "auto_prove()"
                || *domain != Int
                || arg.parse::<i128>().is_err()
                || crate::check::decide(p, arg) != Some(true)
            {
                out.emit(span.clone(), "Unproven", format!("cannot prove {target}"))
            }
        } else {
            let expected = goals(target, names, &vars)?;
            if rhs != "auto_prove()" && evidence(rhs, names)? != expected {
                return Err("wrong proposition for impl".into());
            }
            for goal in expected {
                out.require(span.clone(), &goal, &[])
            }
        }
        return Ok(());
    }
    let raw = lhs[3..].trim();
    let (name, mut params, rest) = definition_head(raw, h)?;
    out.static_heads.insert(span.start, name.into());
    if !crate::source::identifier(name)
        || local.map_or_else(|| names.contains_key(name), |frame| frame.contains(name))
        || signature::value(name, &Names::new()).is_ok()
    {
        return Err(format!("invalid or duplicate name {name}"));
    }
    let start = span.start + lhs.find(raw).unwrap_or(0);
    let site = start..start + name.len();
    let outer = local.map_or(&[][..], |frame| frame.vars);
    let mut scope = outer.to_vec();
    scope.extend_from_slice(&params);
    let mut requires = vec![];
    for premise in &h.premises {
        requires.extend(goals(premise, names, &scope)?);
    }
    let mut abstraction = None;
    let kind = rest.strip_prefix(':').map_or("Type", str::trim);
    let proof_vars = || {
        params
            .iter()
            .filter_map(|v| v.strip_prefix('?').map(str::to_string))
            .collect::<Vec<_>>()
    };
    let implication = !params.is_empty() && params.iter().all(|p| p.starts_with('?'));
    let body = if implication && h.body.is_some() && rest.starts_with('(') {
        Static(Box::new(Term::ProofFunction(named_proof(
            rest,
            rhs,
            &proof_vars(),
        )?)))
    } else if let Some((param, result)) = rest.strip_prefix('(').and_then(|s| s.split_once(')'))
        && result.trim() == ": Prop"
        && h.body.is_none()
    {
        predicate(param, rhs, names)?
    } else if kind == "Effect" && params.is_empty() && h.body.is_none() {
        EffectSet(if rhs == "axiom()" {
            Effects::label(name)
        } else {
            effect(rhs, names, &scope)?
        })
    } else if !implication && classification(kind).is_some() {
        let (expr, suffix) = if h.body.is_some() {
            (rhs, None)
        } else {
            rhs.rsplit_once(" where ")
                .map_or((rhs, None), |(a, b)| (a, Some(b)))
        };
        // Structural contracts retain open variables and proof obligations.
        // Computations use the same function value at application sites.
        match type_definition(params.clone(), rest, expr, names, outer, h.body.is_some()) {
            Ok(fun) => {
                abstraction = Some((fun.group_ends, fun.captures));
                params = fun.params;
                if let Some(p) = suffix {
                    scope.truncate(outer.len());
                    scope.extend_from_slice(&params);
                    requires.extend(goals(p, names, &scope)?);
                }
                requires.extend(fun.requires);
                fun.body
            }
            Err(e) if !h.binders.is_empty() || suffix.is_some() || !requires.is_empty() => {
                return Err(e);
            }
            Err(e) => {
                let term = reduction(
                    raw[name.len()..].trim(),
                    rhs,
                    names,
                    h.body.is_some(),
                    outer,
                )
                .map_err(|err| if err == e { e } else { format!("{e} ({err})") })?;
                params.clear();
                binding.bind(name, term)?
            }
        }
    } else {
        match kind {
            "Kind" => {
                let (k, p) = rhs.split_once('{').ok_or("missing kind refinement")?;
                let p = p.trim_end().strip_suffix('}').ok_or("missing }")?.trim();
                if !matches!(k.trim(), "Effect" | "Prop" | "Type") || !p.contains("$_") {
                    return Err("invalid refined kind".into());
                }
                Static(Box::new(Term::Kind(k.trim().into(), p.into())))
            }
            "Prop" => Static(Box::new(Term::Proposition(goals(rhs, names, &scope)?))),
            _ if kind.ends_with("-> Prop") && rhs.starts_with("def") => {
                let (param, tail) = rhs[3..]
                    .trim_start()
                    .strip_prefix('(')
                    .and_then(|r| r.split_once(')'))
                    .ok_or("expected parameter")?;
                predicate(param, braces(tail)?, names)?
            }
            _ if kind.ends_with("-> Prop") && rhs == "axiom()" => return Ok(()),
            _ if rhs == "auto_prove()" => {
                let gs = goals(kind, names, &scope)?;
                for g in &gs {
                    out.require(span.clone(), g, &[])
                }
                Static(Box::new(Term::Evidence(gs)))
            }
            _ if rhs.starts_with("subtype_transitive(") => {
                let expected = goals(kind, names, &scope)?;
                let proof = transitive(rhs, names)?;
                if expected != proof {
                    return Err("incorrect transitive conclusion".into());
                }
                for g in &expected {
                    out.require(span.clone(), g, &[])
                }
                Static(Box::new(Term::Evidence(expected)))
            }
            _ if implication => {
                let ty = value(kind, names, &proof_vars())?;
                proof(rhs, &ty)?;
                Static(Box::new(Term::ProofFunction(ty)))
            }
            _ => {
                let expected = value(kind, names, &scope)?;
                dictionary(rhs, &expected, names, &scope)?;
                Static(Box::new(Term::Dictionary(expected)))
            }
        }
    };
    let mut def = Definition::new(params, body.clone(), requires);
    if let Some((ends, captures)) = abstraction {
        def.captures = captures;
        def.group_ends = ends;
    }
    let previous = names.insert(name.into(), def);
    if let Site::Local(frame) = binding {
        out.scopes.insert(site.start, span.end..frame.end);
        frame.record(span, name, &body, previous);
    }
    out.symbols.push(Symbol {
        name: name.into(),
        span: site.clone(),
        def: Location {
            file: path.into(),
            span: site,
        },
        ty: body,
        declaration: true,
    });
    Ok(())
}

fn braces(s: &str) -> Result<&str, String> {
    s.trim()
        .strip_prefix('{')
        .and_then(|v| v.strip_suffix('}'))
        .map(str::trim)
        .ok_or_else(|| "expected a braced body".into())
}
fn predicate(param: &str, rhs: &str, names: &Names) -> Result<Ty, String> {
    let (var, domain) = param
        .split_once(':')
        .ok_or("expected a typed predicate parameter")?;
    if !var
        .trim()
        .strip_prefix('$')
        .is_some_and(crate::source::identifier)
    {
        return Err("invalid predicate parameter".into());
    }
    let ty = value(domain, names, &[])?;
    let mut parts = vec![];
    let conjunction = rhs.replace("&&", "&");
    let conjuncts = conjunction.split('&').collect::<Vec<_>>();
    // Logical conjunction of predicate applications is distinct from a
    // bitwise operation in a scalar refinement.
    let named = conjuncts
        .iter()
        .all(|part| part.trim().ends_with(')') && part.trim().starts_with(char::is_uppercase));
    let clauses = if named {
        conjuncts
    } else {
        rhs.split("&&").collect()
    };
    for clause in clauses {
        let clause = clause.trim();
        if let Some((name, argument)) = clause.strip_suffix(')').and_then(|s| s.split_once('('))
            && argument.trim() == var.trim()
            && let Some(Static(t)) = names.get(name.trim()).map(|d| &d.body)
            && let Term::Predicate(domain, p) = t.as_ref()
        {
            if domain.accepts(&ty) != crate::types::Verdict::Ok {
                return Err("wrong predicate domain".into());
            }
            parts.push(p.clone());
            continue;
        }
        let mut body = String::new();
        let mut text = clause;
        while let Some((before, after)) = text.split_once(var.trim()) {
            body.push_str(before);
            body.push_str(
                if after.starts_with(|c: char| c == '_' || c.is_ascii_alphanumeric()) {
                    var.trim()
                } else {
                    "$_"
                },
            );
            text = after;
        }
        body.push_str(text);
        parts.push(body);
    }
    if parts.iter().map(String::len).sum::<usize>() > 65536 {
        return Err("predicate expansion limit".into());
    }
    Ok(Static(Box::new(Term::Predicate(ty, parts.join(" && ")))))
}
fn dictionary(rhs: &str, target: &Ty, names: &Names, vars: &[String]) -> Result<(), String> {
    if let Some(Static(s)) = names.get(rhs).map(|d| &d.body) {
        if let Term::Dictionary(t) = s.as_ref()
            && t == target
        {
            return Ok(());
        }
        return Err("dictionary type mismatch".into());
    }
    if !rhs.starts_with("+{") {
        return Err("expected a dictionary value".into());
    }
    crate::check::terms::value(rhs, target, names, vars)
}
use crate::types::Judgment;
fn evidence(name: &str, names: &Names) -> Result<Vec<Judgment>, String> {
    if let Some(Static(s)) = names.get(name).map(|d| &d.body)
        && let Term::Evidence(gs) = s.as_ref()
    {
        return Ok(gs.clone());
    }
    Err(format!("unknown evidence {name}"))
}
fn transitive(rhs: &str, names: &Names) -> Result<Vec<Judgment>, String> {
    let (first, second) = rhs
        .strip_prefix("subtype_transitive(")
        .and_then(|s| s.strip_suffix(')'))
        .and_then(|s| s.split_once(','))
        .ok_or("expected two proofs")?;
    let second = second.trim().trim_end_matches(',').trim();
    let left = evidence(first.trim(), names)?;
    let right = if let Some(raw) = second
        .strip_prefix("auto_prove<")
        .and_then(|s| s.strip_suffix(">()"))
    {
        let gs = goals(raw, names, &[])?;
        if !matches!(gs.as_slice(),[Judgment::Subtype(a,b)] if b.accepts(a)==crate::types::Verdict::Ok)
        {
            return Err("cannot establish inline subtype".into());
        }
        gs
    } else {
        evidence(second, names)?
    };
    match (left.as_slice(), right.as_slice()) {
        ([Judgment::Subtype(a, b)], [Judgment::Subtype(c, d)]) if b == c => {
            Ok(vec![Judgment::Subtype(a.clone(), d.clone())])
        }
        _ => Err("subtype premises do not compose".into()),
    }
}

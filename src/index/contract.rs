use super::*;
use crate::types::{Static as Term, Ty};
use crate::{Span, Symbol, signature::contract::*, syntax::Header, types::Effects};

pub(crate) fn head<'a>(
    raw: &'a str,
    h: &Header,
) -> Result<(&'a str, Vec<String>, &'a str), String> {
    let mut groups = h.binders.clone();
    let end = raw
        .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .unwrap_or(raw.len());
    let name = &raw[..end];
    let mut rest = raw[end..].trim_start();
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
pub(super) fn collect(
    (path, pkg): (&str, &str),
    span: &Span,
    text: &str,
    h: &Header,
    names: &mut Names,
    idx: &mut Index,
    out: &mut Report,
) -> Result<(), String> {
    let (lhs, rhs) = text.split_once('=').ok_or("expected =")?;
    let rhs = rhs.trim();
    if let Some(target) = lhs.strip_prefix("impl") {
        if rhs.starts_with("axiom()") {
            return Ok(());
        }
        let (_, vars, target) = head(target, h)?;
        let target = target.trim();
        if let Ok(expected) = value(target, names, &vars) {
            dictionary(rhs, &expected, names)?;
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
    let data = lhs.starts_with("data");
    let raw = lhs[if data { 4 } else { 3 }..].trim();
    let (name, mut params, rest) = head(raw, h)?;
    if !crate::rules::identifier(name)
        || names.contains_key(name)
        || signature::value(name, &Names::new()).is_ok()
    {
        return Err(format!("invalid or duplicate name {name}"));
    }
    let start = span.start + lhs.find(raw).unwrap_or(0);
    let site = start..start + name.len();
    if data {
        if !rest.is_empty() || !extension::valid_name(name) {
            return Err("invalid data head".into());
        }
        let mut variants = vec![];
        let mut depth = 0;
        let mut prev = 0;
        for (i, b) in rhs.bytes().chain(std::iter::once(b'|')).enumerate() {
            match b {
                b'(' => depth += 1,
                b')' => depth -= 1,
                b'|' if depth == 0 => {
                    let s = rhs[prev..i].trim();
                    let pos =
                        span.start + text.len() - rhs.len() + i - rhs[prev..i].trim_start().len();
                    variants.push((pos..pos + s.len(), s));
                    prev = i + 1;
                }
                _ => {}
            }
        }
        if depth != 0 {
            return Err("unbalanced constructor".into());
        }
        let data_name = name.to_owned();
        data::register(
            (path, pkg),
            (name.into(), params),
            variants,
            true,
            names,
            idx,
            out,
        );
        out.symbols.push(Symbol {
            name: data_name.clone(),
            span: site.clone(),
            def: Location {
                file: path.into(),
                span: site,
            },
            ty: names[&data_name].body.clone(),
            declaration: true,
        });
        return Ok(());
    }
    let body = if let Some((param, rest)) = rest.strip_prefix('(').and_then(|s| s.split_once(')')) {
        if rest.trim() != ": Prop" {
            return Err("expected : Prop".into());
        }
        predicate(param, rhs, names)?
    } else {
        let kind = rest
            .strip_prefix(':')
            .ok_or("expected a classification after :")?
            .trim();
        match kind {
            "Type -> Type" | "(Type, Type) -> Type" | "Effect -> Effect" => {
                let (params_text, tail) = rhs
                    .strip_prefix("def<")
                    .and_then(|s| s.split_once('>'))
                    .ok_or("expected anonymous def")?;
                params = parameters(&[params_text.into()])?;
                if params.len() != kind.matches("Type").count().saturating_sub(1).max(1)
                    || params
                        .iter()
                        .any(|p| p.starts_with('!') != kind.starts_with("Effect"))
                {
                    return Err("kind mismatch".into());
                }
                let body = braces(tail)?;
                if kind.starts_with("Effect") {
                    Static(Box::new(Term::EffectFunction(body.into())))
                } else {
                    value(body, names, &params)?
                }
            }
            "Kind" => {
                let (k, p) = rhs.split_once('{').ok_or("missing kind refinement")?;
                let p = p.trim_end().strip_suffix('}').ok_or("missing }")?.trim();
                if !matches!(k.trim(), "Effect" | "Prop" | "Type") || !p.contains("$_") {
                    return Err("invalid refined kind".into());
                }
                Static(Box::new(Term::Kind(k.trim().into(), p.into())))
            }
            "Prop" => Static(Box::new(Term::Proposition(goals(rhs, names, &params)?))),
            _ if kind.ends_with("-> Prop") && rhs.starts_with("def") => {
                let (param, tail) = rhs[3..]
                    .trim_start()
                    .strip_prefix('(')
                    .and_then(|r| r.split_once(')'))
                    .ok_or("expected parameter")?;
                predicate(param, braces(tail)?, names)?
            }
            "Type" => value(rhs, names, &params)?,
            "Effect" => EffectSet(if rhs == "axiom()" {
                Effects::label(name)
            } else {
                effect(rhs, names, &params)?
            }),
            _ if kind.ends_with("-> Prop") && rhs == "axiom()" => return Ok(()),
            _ if rhs == "auto_prove()" => {
                let gs = goals(kind, names, &params)?;
                for g in &gs {
                    out.require(span.clone(), g, &[])
                }
                Static(Box::new(Term::Evidence(gs)))
            }
            _ if rhs.starts_with("subtype_transitive(") => {
                let expected = goals(kind, names, &params)?;
                let proof = transitive(rhs, names)?;
                if expected != proof {
                    return Err("incorrect transitive conclusion".into());
                }
                for g in &expected {
                    out.require(span.clone(), g, &[])
                }
                Static(Box::new(Term::Evidence(expected)))
            }
            _ if params.iter().all(|p| p.starts_with('?')) && !params.is_empty() => {
                let vars = params.iter().map(|v| v[1..].into()).collect::<Vec<_>>();
                let ty = value(kind, names, &vars)?;
                crate::check::terms::proof(rhs, &ty)?;
                Static(Box::new(Term::Value(ty)))
            }
            _ => {
                let expected = value(kind, names, &params)?;
                dictionary(rhs, &expected, names)?;
                Static(Box::new(Term::Value(expected)))
            }
        }
    };
    out.symbols.push(Symbol {
        name: name.into(),
        span: site.clone(),
        def: Location {
            file: path.into(),
            span: site,
        },
        ty: body.clone(),
        declaration: true,
    });
    names.insert(name.into(), Definition { params, body });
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
        .is_some_and(crate::rules::identifier)
    {
        return Err("invalid predicate parameter".into());
    }
    let ty = value(domain, names, &[])?;
    Ok(Static(Box::new(Term::Predicate(
        ty,
        rhs.replace(var.trim(), "$_"),
    ))))
}
fn dictionary(rhs: &str, target: &Ty, names: &Names) -> Result<(), String> {
    if let Some(Static(s)) = names.get(rhs).map(|d| &d.body) {
        if let Term::Value(t) = s.as_ref() {
            if t == target {
                return Ok(());
            }
        }
        return Err("dictionary type mismatch".into());
    }
    if !rhs.starts_with("+{") {
        return Err("expected a dictionary value".into());
    }
    crate::check::terms::value(rhs, target, names)
}
use crate::types::Judgment;
fn evidence(name: &str, names: &Names) -> Result<Vec<Judgment>, String> {
    if let Some(Static(s)) = names.get(name).map(|d| &d.body) {
        if let Term::Evidence(gs) = s.as_ref() {
            return Ok(gs.clone());
        }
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

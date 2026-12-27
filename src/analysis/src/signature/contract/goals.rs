//! Lower propositions to judgments and collect the obligations introduced
//! by their type arguments. Discharge belongs to analysis after inference.
use super::*;

pub(crate) fn goals(s: &str, names: &Names, vars: &[String]) -> Parse<Vec<Judgment>> {
    formula(s, names, vars, 0)
}
fn formula(s: &str, names: &Names, vars: &[String], depth: u8) -> Parse<Vec<Judgment>> {
    if depth >= 40 {
        return Err("logical nesting limit".into());
    }
    let s = s.trim();
    let nested = |part: &str| formula(part, names, vars, depth + 1);
    for ops in ["|", "&,"] {
        let parts = parts(s, ops);
        if parts.len() > 1 {
            let arms = parts.into_iter().map(nested).collect::<Parse<Vec<_>>>()?;
            return Ok(if ops == "|" {
                vec![Judgment::Or(arms)]
            } else {
                arms.into_iter().flatten().collect()
            });
        }
    }
    if let Some(inner) = s.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        return nested(inner);
    }
    if let Some(body) = s.strip_prefix("Implies<").and_then(|s| s.strip_suffix('>')) {
        let parts = parts(body, ",");
        let [a, b] = parts.as_slice() else {
            return Err("expected two propositions".into());
        };
        return Ok(vec![Judgment::Implies(nested(a)?, nested(b)?)]);
    }
    if let Some((name, v)) = s.strip_suffix(')').and_then(|s| s.split_once('('))
        && let Some(Static(t)) = names.get(name.trim()).map(|d| &d.body)
        && let Term::Predicate(domain, p) = t.as_ref()
    {
        let v = v.trim();
        let literal = if v.parse::<i128>().is_ok() {
            Int
        } else if v.len() >= 2
            && v.starts_with(['\'', '"'])
            && v.as_bytes().first() == v.as_bytes().last()
        {
            Str
        } else {
            return Err("expected literal predicate argument".into());
        };
        if domain.accepts(&literal) != crate::types::Verdict::Ok {
            return Err("wrong predicate domain".into());
        }
        return Ok(vec![Judgment::Decision(name.into(), p.clone(), v.into())]);
    }
    if let Some(Static(t)) = names.get(s).map(|d| &d.body)
        && let Term::Proposition(gs) = t.as_ref()
    {
        return Ok(gs.clone());
    }
    let mut p = parser(s, names, vars);
    let mut result = vec![];
    loop {
        let key = p.qualified()?;
        let close = p.arguments()?;
        let goal = match key.as_str() {
            "IsSubtype" => {
                let a = p.contract()?;
                p.need(",")?;
                Judgment::Subtype(a, p.contract()?)
            }
            "IsSubset" => {
                let a = p.effect_union()?;
                p.need(",")?;
                Judgment::Effects(Some(a), Some(p.effect_union()?))
            }
            _ => {
                let mut args = vec![];
                loop {
                    let saved = p.s;
                    let e = p.name().is_ok_and(|v| {
                        v == "Pure"
                            || p.vars.contains(&format!("!{v}"))
                            || matches!(names.get(&v).map(|d| &d.body), Some(EffectSet(_)))
                    });
                    p.s = saved;
                    let ctor = ["ArrayRef", "HashRef", "ScalarRef"].iter().any(|n| {
                        p.s.trim_start()
                            .strip_prefix(n)
                            .is_some_and(|tail| tail.trim_start().starts_with([',', '>', ')']))
                    });
                    args.push(if ctor {
                        Named(p.name()?)
                    } else if e || key == "IsDisjoint" && matches!(args.first(), Some(EffectSet(_)))
                    {
                        EffectSet(p.effect_union()?)
                    } else {
                        p.contract()?
                    });
                    if !p.eat(",") {
                        break;
                    }
                }
                Judgment::Predicate(key, args)
            }
        };
        if let Judgment::Predicate(name, args) = &goal {
            if let Some(Definition {
                body: Static(term),
                params,
                ..
            }) = names.get(name)
            {
                if let Term::Proposition(gs) = term.as_ref() {
                    if args.len() != params.len() {
                        return Err(format!("wrong arity for {name}"));
                    }
                    let bindings = params.iter().cloned().zip(args.iter().cloned()).collect();
                    result.extend(gs.iter().map(|g| g.subst(&bindings)))
                } else {
                    return Err(format!("{name} is not a proposition"));
                }
            } else {
                result.push(goal)
            }
        } else {
            result.push(goal)
        }
        p.need(close)?;
        if !p.eat("&") && !p.eat(",") {
            break;
        }
    }
    p.end()?;
    result.extend(p.obligations);
    Ok(result)
}

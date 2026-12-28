//! Lower propositions to judgments and collect the obligations introduced
//! by their type arguments. Discharge belongs to analysis after inference.
use super::*;

// Closed judgments never enter the open rule database.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Relation {
    Subtype,
    Subset,
    Equal,
    Disjoint,
}
fn relation(name: &str) -> Option<Relation> {
    Some(match name {
        "IsSubtype" => Relation::Subtype,
        "IsSubset" => Relation::Subset,
        "IsEqual" => Relation::Equal,
        "IsDisjoint" => Relation::Disjoint,
        _ => return None,
    })
}
pub(crate) fn reserved_relation(name: &str) -> bool {
    relation(name).is_some()
}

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
        && let Term::Predicate {
            domain,
            body: p,
            ordinary_arithmetic,
        } = t.as_ref()
    {
        if !ordinary_arithmetic && crate::stdlib::policy::needs_ordinary_arithmetic(p) {
            return Err("cannot decide integer arithmetic under a numeric pragma".into());
        }
        let v = v.trim();
        let literal = if crate::syntax::integer_literal(v).is_some() {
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
        let relation = relation(&key);
        let goal = match relation {
            Some(Relation::Subtype) => {
                let a = p.contract()?;
                p.need(",")?;
                Judgment::Subtype(a, p.contract()?)
            }
            Some(Relation::Subset) => {
                let a = p.effect_union()?;
                p.need(",")?;
                Judgment::Effects(Some(a), Some(p.effect_union()?))
            }
            _ => {
                let mut args = vec![];
                loop {
                    let saved = p.s;
                    let name = p.qualified().ok();
                    let e = name.as_ref().is_some_and(|v| p.effect_name(v));
                    let ctor = p.s.trim_start().starts_with([',', '>', ')'])
                        && name
                            .as_deref()
                            .and_then(super::functions::builtin_constructor)
                            .is_some();
                    p.s = saved;
                    args.push(if ctor {
                        Named(p.name()?)
                    } else if e
                        || relation == Some(Relation::Disjoint)
                            && matches!(args.first(), Some(EffectSet(_)))
                    {
                        EffectSet(p.effect_union()?)
                    } else {
                        p.contract()?
                    });
                    if !p.eat(",") {
                        break;
                    }
                }
                if let Some(closed) = relation {
                    let [a, b]: [Ty; 2] = args
                        .try_into()
                        .map_err(|_| format!("expected two arguments for {key}"))?;
                    if matches!(a, EffectSet(_)) != matches!(b, EffectSet(_)) {
                        return Err(format!("mixed type and effect arguments to {key}"));
                    }
                    if closed == Relation::Equal {
                        Judgment::Equal(a, b)
                    } else {
                        Judgment::Disjoint(a, b)
                    }
                } else {
                    Judgment::Predicate(key, args)
                }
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

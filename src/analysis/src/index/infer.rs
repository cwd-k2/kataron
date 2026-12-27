//! Parameter sources for Perl subs without an explicit contract.
use super::*;
use crate::types::Ty;

// A partial annotation may already bind some type variables. Fill only
// unannotated inputs and avoid capturing the user's names.
pub(crate) fn generalize_inputs(sig: &mut Sig, inferred: Sig) {
    for (slot, ty) in sig.args.iter_mut().zip(inferred.args) {
        if *slot == Unknown
            && let Var(mut name) = ty
        {
            while sig.vars.contains(&name) {
                name.push('_');
            }
            sig.vars.push(name.clone());
            *slot = Var(name);
        }
    }
}

pub(super) fn signature(n: Expr<'_>, ps: &[Expr<'_>]) -> Sig {
    projection(n, ps, |_| false)
}

pub(crate) fn projection<'s>(
    n: Expr<'s>,
    ps: &[Expr<'s>],
    attaches: impl std::ops::Fn(Expr<'s>) -> bool,
) -> Sig {
    let signature = n.child("signature").is_some();
    let (vars, setup) = if signature {
        (ps.iter().filter_map(|p| p.first()).collect(), 0)
    } else {
        let inputs = crate::ir::ParameterSetup::read(n);
        (inputs.vars, inputs.statements)
    };
    let mut sig = Sig {
        implicit_args: false,
        vars: vec![],
        requires: vec![],
        args: vec![Unknown; vars.len()],
        ret: Unknown,
        effects: None,
    };
    let Some(block) = n.field("body") else {
        return sig;
    };
    let stmts = block.children();
    let Some(result) = stmts.last().and_then(|n| n.first()) else {
        return sig;
    };
    if stmts.len() != setup + 1 {
        return sig;
    }
    // A projection or a fresh structure made only from inputs is
    // polymorphic. Avoid generalizing values consumed by other operations.
    let mut positions = std::collections::BTreeSet::new();
    let direct = vars.is_empty() && n.child("signature").is_none();
    let mut pending = vec![result];
    let mut used = std::collections::BTreeSet::new();
    while let Some(site) = pending.pop() {
        match site.kind() {
            _ if attaches(site) => {
                let Some(args) = site.field("arguments") else {
                    return sig;
                };
                let args = args.list();
                let ([obj] | [obj, _]) = args.as_slice() else {
                    return sig;
                };
                let obj = obj.without_hashref_plus();
                if obj.kind() != "anonymous_hash_expression"
                    || args.get(1).is_some_and(|v| {
                        v.kind() != "scalar"
                            && v.text() != "__PACKAGE__"
                            && extension::literal(*v).is_none()
                    })
                {
                    return sig;
                }
                pending.push(obj);
            }
            "array_element_expression" if direct => {
                // Bound the dense parameter vector even for huge literal indices.
                let Some(index) = site.argument_index().filter(|i| *i < 64) else {
                    return sig;
                };
                positions.insert(index);
            }
            "scalar" => {
                used.insert(site.text());
            }
            "return_expression"
            | "list_expression"
            | "parenthesized_expression"
            | "anonymous_hash_expression"
            | "anonymous_array_expression" => pending.extend(site.children()),
            "unary_expression" if site.text().starts_with('+') => pending.extend(site.children()),
            "number"
            | "string_literal"
            | "autoquoted_bareword"
            | "boolean"
            | "undef_expression" => {}
            _ => return sig,
        }
    }
    for index in positions {
        let var = format!("T{}", index + 1);
        sig.args.resize(index + 1, Unknown);
        sig.vars.push(var.clone());
        sig.args[index] = Var(var);
    }
    for (i, v) in vars.iter().enumerate() {
        if used.contains(v.text())
            && v.kind() == "scalar"
            && ps.get(i).is_none_or(|p| p.field("default").is_none())
        {
            let var = format!("T{}", i + 1);
            sig.vars.push(var.clone());
            sig.args[i] = Var(var);
        }
    }
    sig
}

/// Identify the first input by declaration site. A discarded or slurpy
/// first parameter does not make a later scalar the invocant.
pub(crate) fn receiver(sub: Expr<'_>) -> Option<Expr<'_>> {
    if sub.child("signature").is_some() {
        return crate::source::params(sub).first()?.child("scalar");
    }
    crate::ir::ParameterSetup::read(sub)
        .vars
        .first()
        .copied()
        .filter(|v| v.kind() == "scalar")
}

// The only consumed argument must be the class, with the remainder
// copied verbatim into fresh storage. No intervening call can change @_.
pub(crate) fn named_constructor<'s>(
    n: Expr<'s>,
    attaches: impl std::ops::Fn(Expr<'s>) -> bool,
) -> Option<ResultSource> {
    if n.child("signature").is_some() {
        return None;
    }
    let stmts = n.field("body")?.children();
    let [first, last] = stmts.as_slice() else {
        return None;
    };
    let var = crate::ir::ParameterSetup::single_shift(*first)?;
    let mut call = last.first()?;
    if call.kind() == "return_expression" {
        call = call.first()?
    }
    if !attaches(call) {
        return None;
    }
    let args = call.field("arguments")?.list();
    let [payload, class] = args.as_slice() else {
        return None;
    };
    let payload = payload.without_hashref_plus();
    if class.text() != var.text()
        || payload.kind() != "anonymous_hash_expression"
        || payload.children().len() != 1
        || !crate::ir::is_arguments(payload.first()?)
    {
        return None;
    }
    Some(ResultSource::NamedFields)
}

pub(crate) const LIST_PREFIX: usize = 8;

// A recursive list producer can add a slot on every pass. Once a
// growing prefix is established, retain a bound on its elements without
// promising a finite arity. The scalar projection is independent.
fn recursive_list(previous: &Ty, result: &Ty) -> Option<Ty> {
    fn list(t: &Ty) -> Option<&Ty> {
        if let Union(arms) = t
            && arms.len() == 2
            && arms.contains(&Undef)
        {
            return arms.iter().find(|t| **t != Undef);
        }
        Some(t)
    }
    // Optional branches may have already widened the tail slots. Growth
    // can then appear between a stable prefix and a stable suffix.
    fn extends(a: &[Ty], b: &[Ty]) -> bool {
        let shared = a.iter().zip(b).take_while(|(x, y)| x == y).count();
        b.ends_with(&a[shared..])
    }
    let elem = match (list(previous)?, list(result)?) {
        (Tuple(a), Tuple(b)) if a.len() >= LIST_PREFIX && b.len() > a.len() && extends(a, b) => {
            b.iter().cloned().fold(Never, Ty::join)
        }
        (Context(_, old), Array(elem)) if matches!(old.as_ref(), Array(_)) => *elem.clone(),
        _ => return None,
    };
    Some(Context(Box::new(Unknown), Box::new(elem.array())))
}

pub(crate) fn result_bound(f: &mut Function, mut body: Ty, recursive: bool) {
    if recursive && let Some(list) = recursive_list(&f.sig.ret, &body) {
        body = list;
    }
    // Avoid retaining an exponentially growing result for recursive
    // structural calls. Callers will see an unchecked result.
    // Once widened, never restart the same growth from Unknown in this snapshot.
    f.widened |= !body.within_budget();
    f.sig.ret = if f.widened { Unknown } else { body };
}

// Walk only unresolved call edges. A successful declaration supplies a
// cut point. An unresolved leaf is diagnosed at its original call site.
pub(crate) fn check_cycles(
    scopes: &BTreeMap<&str, Scope<'_>>,
    idx: &Index,
    reports: &mut crate::Reports,
    mut cycle: impl FnMut(&str),
) {
    let unknown = idx
        .iter()
        .filter(|(_, f)| f.sig.ret.uncertain() || f.sig.effects.is_none())
        .map(|(id, f)| ((f.def.file.as_str(), f.def.span.start), id.as_str()))
        .collect::<BTreeMap<_, _>>();
    if unknown.is_empty() {
        return;
    }
    let mut edges = BTreeMap::new();
    for (path, report) in reports.iter() {
        for &(_, n) in &scopes[path.as_str()].sites {
            let (Some(name), Some(block)) = (n.field("name"), n.field("body")) else {
                continue;
            };
            let Some(&id) = unknown.get(&(path.as_str(), name.span().start)) else {
                continue;
            };
            let span = block.span();
            let calls = report
                .symbols
                .iter()
                .filter(|s| !s.declaration && matches!(s.ty, Fn(_)) && span.contains(&s.span.start))
                .filter_map(|s| {
                    unknown
                        .get(&(s.def.file.as_str(), s.def.span.start))
                        .copied()
                })
                .collect::<Vec<_>>();
            edges.insert(id, calls);
        }
    }
    for (&id, links) in &edges {
        let mut pending = links.clone();
        let mut seen = std::collections::BTreeSet::new();
        while let Some(next) = pending.pop() {
            if next == id {
                let site = &idx[id].def;
                cycle(&site.file);
                let r = reports.get_mut(&site.file).unwrap();
                r.emit(
                    site.span.clone(),
                    "Unchecked",
                    format!(
                        "recursive inference for {id} needs an explicit result or effect bound"
                    ),
                );
                r.issues.sort_by_key(|d| d.span.start);
                break;
            }
            if seen.insert(next)
                && let Some(xs) = edges.get(next)
            {
                pending.extend(xs);
            }
        }
    }
}

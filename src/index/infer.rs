//! Parameter sources for Perl subs without an explicit contract.
use super::*;
use crate::types::Ty;

pub(super) fn signature(n: Expr<'_>, ps: &[Expr<'_>]) -> Sig {
    let vars = if n.child("signature").is_some() {
        ps.iter().filter_map(|p| p.first()).collect()
    } else {
        implicit_parameters(n)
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
    let setup = if n.child("signature").is_some() {
        0
    } else if !vars.is_empty()
        && vars[0].kind() == "scalar"
        && stmts
            .first()
            .and_then(|s| s.first())
            .is_some_and(|s| s.get("right") == "@_")
    {
        1
    } else {
        vars.len()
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
            _ if site.get("function") == "bless" => {
                let Some(args) = site.field("arguments") else {
                    return sig;
                };
                let args = args.list();
                if !matches!(args.as_slice(),[obj] | [obj,_] if obj.kind()=="anonymous_hash_expression")
                    || args.get(1).is_some_and(|v| {
                        v.kind() != "scalar"
                            && v.text() != "__PACKAGE__"
                            && extension::literal(*v).is_none()
                    })
                {
                    return sig;
                }
                pending.push(args[0]);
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
            && !ps.get(i).is_some_and(|p| p.field("default").is_some())
        {
            let var = format!("T{}", i + 1);
            sig.vars.push(var.clone());
            sig.args[i] = Var(var);
        }
    }
    sig
}

pub(crate) fn implicit_parameters(n: Expr<'_>) -> Vec<Expr<'_>> {
    let mut vars = vec![];
    let Some(body) = n.field("body") else {
        return vars;
    };
    for stmt in body.children() {
        if matches!(stmt.kind(), "comment" | "pod") {
            continue;
        }
        let Some(assign) = stmt.first() else { break };
        let Some(l) = assign.field("left") else { break };
        if l.kind() != "variable_declaration" {
            break;
        }
        if let Some(v) = l.field("variable") {
            if v.kind() != "scalar"
                || !matches!(assign.get("right"), "shift" | "shift()" | "shift @_")
            {
                break;
            }
            vars.push(v)
        } else if matches!(assign.get("right"), "shift" | "shift()" | "shift @_")
            && let [v] = l.children().as_slice()
            && v.kind() == "scalar"
        {
            vars.push(*v)
        } else if matches!(
            assign
                .get("right")
                .split_whitespace()
                .collect::<String>()
                .as_str(),
            "@_" | "(shift,@_)" | "(shift(),@_)"
        ) {
            vars.extend(
                l.children()
                    .into_iter()
                    .take_while(|v| matches!(v.kind(), "scalar" | "undef_expression")),
            );
            break;
        } else {
            break;
        }
    }
    vars
}

// The only consumed argument must be the class, with the remainder
// copied verbatim into fresh storage. No intervening call can change @_.
pub(crate) fn named_constructor(n: Expr<'_>) -> Option<ResultSource> {
    if n.child("signature").is_some() {
        return None;
    }
    let stmts = n.field("body")?.children();
    let [first, last] = stmts.as_slice() else {
        return None;
    };
    let setup = first.first()?;
    let var = setup.field("left")?.field("variable")?;
    if setup.field("left")?.kind() != "variable_declaration"
        || var.kind() != "scalar"
        || !matches!(setup.get("right"), "shift" | "shift()" | "shift @_")
    {
        return None;
    }
    let mut call = last.first()?;
    if call.kind() == "return_expression" {
        call = call.first()?
    }
    if call.get("function") != "bless" {
        return None;
    }
    let args = call.field("arguments")?.list();
    let [payload, class] = args.as_slice() else {
        return None;
    };
    if class.text() != var.text()
        || payload.kind() != "anonymous_hash_expression"
        || payload.children().len() != 1
        || payload.first()?.text() != "@_"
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
    docs: &BTreeMap<String, crate::Document>,
    idx: &Index,
    reports: &mut crate::Reports,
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
        let doc = &docs[path];
        for (_, n) in declarations(doc.root()) {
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
            if seen.insert(next) {
                if let Some(xs) = edges.get(next) {
                    pending.extend(xs);
                }
            }
        }
    }
}

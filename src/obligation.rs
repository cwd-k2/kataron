use crate::{
    Report,
    extension::literal,
    signature,
    syntax::Expr,
    types::{Bindings, Ty, Ty::*},
};

// Closed scalar inclusion only. Unknown, callbacks and arbitrary predicate
// implications cannot be discharged by the ordinary gradual compatibility test.
fn scalar(t: &Ty) -> bool {
    match t {
        Int | Num | Bool | Str | Undef | Any | Never => true,
        Refined(_, base) => scalar(base),
        Union(ts) => ts.iter().all(scalar),
        _ => false,
    }
}
fn derives(from: &Ty, to: &Ty) -> bool {
    match (from, to) {
        (Never, _) | (_, Any) | (Int, Num) => true,
        (Union(ts), t) => ts.iter().all(|s| derives(s, t)),
        (s, Union(ts)) => ts.iter().any(|t| derives(s, t)),
        (s, t) if s == t => true,
        (Refined(_, base), t) => derives(base, t),
        _ => false,
    }
}

// Fail closed if an assertion was hidden in control flow that the declaration
// pass would skip. Only direct statements of a top-level BEGIN are obligations.
pub(crate) fn check_claim_positions(root: Expr<'_>, out: &mut Report) {
    if !root.text().contains("assert_subtype") {
        return;
    }
    let mut allowed = std::collections::BTreeSet::new();
    for phase in root
        .children()
        .into_iter()
        .filter(|x| x.kind() == "phaser_statement" && x.text().starts_with("BEGIN"))
    {
        if let Some(block) = phase.child("block") {
            for stmt in block.children() {
                if let Some(call) = stmt
                    .first()
                    .filter(|x| x.get("function") == "assert_subtype")
                {
                    allowed.insert(call.span().start);
                }
            }
        }
    }
    let mut todo = vec![root];
    while let Some(node) = todo.pop() {
        if node.get("function").split("::").last() == Some("assert_subtype")
            && !allowed.contains(&node.span().start)
        {
            out.emit(
                node.span(),
                "InvalidClaim",
                "assert_subtype must be a direct statement in BEGIN",
            );
        }
        todo.extend(node.children());
    }
}

pub(crate) fn claim(n: Expr<'_>, names: &Bindings, out: &mut Report) {
    let args = n.field("arguments").map(Expr::list).unwrap_or_default();
    let read = |x| signature::value(literal(x).ok_or("expected a literal type")?, names);
    let parsed = match args.as_slice() {
        [a, b] => read(*a).and_then(|s| read(*b).map(|t| (s, t))),
        _ => Err("expected two literal types".to_string()),
    };
    match parsed {
        Ok((s, t)) if !scalar(&s) || !scalar(&t) => out.emit(
            n.span(),
            "UnsupportedClaim",
            "only closed scalar types and their unions can be checked",
        ),
        Ok((s, t)) if !derives(&s, &t) => out.emit(
            n.span(),
            "UnprovenSubtype",
            format!("cannot derive {s} <: {t}"),
        ),
        Err(e) => out.emit(n.span(), "InvalidClaim", e),
        _ => {}
    }
}

//! A literal specification describes a possible write, not a
//! guarantee that the write occurs.
use crate::{stdlib::Pairs, syntax::Expr, types::Ty};

fn value(table: &Pairs, spec: &str) -> Option<Ty> {
    let (names, kind) = spec
        .split_once(|c: char| table.separators.contains(c))
        .unwrap_or((spec, ""));
    if names.is_empty()
        || !names
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || table.punctuation.contains(c))
    {
        return None;
    }
    if kind.is_empty() {
        Some(table.default.clone())
    } else {
        table.suffixes.get(kind).cloned()
    }
}
pub(super) fn writes<'a>(
    table: &Pairs,
    args: &[(Expr<'a>, Ty)],
) -> Result<Vec<(Expr<'a>, Ty)>, &'static str> {
    let (pairs, remainder) = args.as_chunks::<2>();
    let mut writes = vec![];
    for pair in pairs {
        let spec = crate::extension::literal(pair[0].0).and_then(|spec| value(table, spec));
        let target = pair[1].0;
        let var = target
            .first()
            .filter(|_| target.kind() == "refgen_expression")
            .map(|v| v.field("variable").unwrap_or(v));
        match (spec, var) {
            (Some(ty), Some(v)) if v.kind() == "scalar" => writes.push((v, ty)),
            _ => return Err("dynamic specification or destination"),
        }
    }
    if !remainder.is_empty() {
        return Err("unpaired specification");
    }
    Ok(writes)
}

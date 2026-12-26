//! A literal option specification describes a possible write, not a
//! guarantee that the user supplied that option.
use crate::{
    syntax::Expr,
    types::{Ty, Ty::*},
};

fn option_value(spec: &str) -> Option<Ty> {
    let (names, kind) = spec.split_once(['=', ':']).unwrap_or((spec, ""));
    if names.is_empty()
        || !names
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-|!?+".contains(c))
    {
        return None;
    }
    match kind {
        "" | "i" | "o" => Some(Int),
        "s" => Some(Str),
        "f" => Some(Num),
        _ => None,
    }
}
pub(super) fn writes<'a>(args: &[(Expr<'a>, Ty)]) -> Result<Vec<(Expr<'a>, Ty)>, &'static str> {
    let (pairs, remainder) = args.as_chunks::<2>();
    let mut writes = vec![];
    for pair in pairs {
        let spec = crate::extension::literal(pair[0].0).and_then(option_value);
        let target = pair[1].0;
        let var = target
            .first()
            .filter(|_| target.kind() == "refgen_expression")
            .map(|v| v.field("variable").unwrap_or(v));
        match (spec, var) {
            (Some(ty), Some(v)) if v.kind() == "scalar" => writes.push((v, ty)),
            _ => return Err("dynamic option specification or destination"),
        }
    }
    if !remainder.is_empty() {
        return Err("unpaired option specification");
    }
    Ok(writes)
}

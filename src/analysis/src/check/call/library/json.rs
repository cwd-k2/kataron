//! Literal JSON has known fields. Dynamic input needs validation before
//! any assumption about its shape can be used as evidence.
use crate::types::{Ty, Ty::*};
use serde_json::Value;

fn shape(v: Value) -> Ty {
    match v {
        Value::Null => Undef,
        Value::Bool(_) => Bool,
        Value::String(_) => Str,
        Value::Number(n) if n.is_i64() => Int,
        Value::Number(_) => Num,
        Value::Object(fields) => Record(
            fields
                .into_iter()
                .map(|(k, v)| (k, (shape(v), false)))
                .collect(),
        ),
        Value::Array(items) => items.into_iter().map(shape).fold(Never, Ty::join).array(),
    }
}
pub(super) fn decode(text: &str) -> Option<Ty> {
    if !text.is_ascii() || text.len() > 65536 {
        return None;
    }
    let ty = shape(serde_json::from_str(text).ok()?);
    ty.within_budget().then_some(ty)
}

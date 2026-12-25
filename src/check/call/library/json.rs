//! Literal JSON has known fields. Dynamic input needs validation before
//! any assumption about its shape can be used as evidence.
use super::*;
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
impl Check<'_> {
    pub(super) fn json_input(&mut self, arg: Expr<'_>) -> Ty {
        if let Some(text) = crate::extension::literal(arg)
            .or_else(
                || match self.env.get(&self.program.binding(arg))?.shape.as_deref()? {
                    relations::Shape::Text(s) => Some(s.as_str()),
                    _ => None,
                },
            )
            .filter(|s| s.is_ascii() && s.len() <= 65536)
        {
            if let Ok(value) = serde_json::from_str(text) {
                let ty = shape(value);
                if ty.within_budget() {
                    return ty;
                }
            }
        }
        self.out.emit(
            arg.span(),
            "Unchecked",
            "JSON input has no statically known shape",
        );
        Unknown
    }
}

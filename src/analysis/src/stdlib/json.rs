//! Literal JSON has known fields. Dynamic input needs validation before
//! any assumption about its shape can be used as evidence.
use crate::types::{Ty, Ty::*};
use serde_json::Value;

pub(crate) struct JsonTypes {
    null: Ty,
    boolean: Ty,
    integer: Ty,
    number: Ty,
    text: Ty,
}

impl JsonTypes {
    pub(super) fn link(types: &[&str]) -> Result<Self, String> {
        let [null, boolean, integer, number, text] = types else {
            return Err("expected five JSON scalar types".into());
        };
        let value = |s| crate::signature::value(s, &Default::default());
        Ok(Self {
            null: value(null)?,
            boolean: value(boolean)?,
            integer: value(integer)?,
            number: value(number)?,
            text: value(text)?,
        })
    }
    fn shape(&self, v: Value) -> Ty {
        match v {
            Value::Null => self.null.clone(),
            Value::Bool(_) => self.boolean.clone(),
            Value::String(_) => self.text.clone(),
            Value::Number(n) if n.is_i64() => self.integer.clone(),
            Value::Number(_) => self.number.clone(),
            Value::Object(fields) => Record(
                fields
                    .into_iter()
                    .map(|(k, v)| (k, (self.shape(v), false)))
                    .collect(),
            ),
            Value::Array(items) => items
                .into_iter()
                .map(|v| self.shape(v))
                .fold(Never, Ty::join)
                .array(),
        }
    }
    pub(crate) fn decode(&self, text: &str) -> Option<Ty> {
        if !text.is_ascii() || text.len() > 65536 {
            return None;
        }
        let ty = self.shape(serde_json::from_str(text).ok()?);
        ty.within_budget().then_some(ty)
    }
}

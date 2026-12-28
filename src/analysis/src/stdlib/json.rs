//! Literal JSON has known fields. Dynamic input needs validation before
//! any assumption about its shape can be used as evidence.
use crate::types::reduction::{Function, Kind, Value as Input};
use crate::types::{Ty, Ty::*};
use serde_json::Value;

pub(crate) struct JsonTypes {
    null: Ty,
    boolean: Ty,
    integer: Ty,
    number: Ty,
    text: Ty,
    optional: bool,
    array: &'static Function,
}

impl JsonTypes {
    pub(super) fn link(types: &[&str]) -> Result<Self, String> {
        let [
            null,
            boolean,
            integer,
            number,
            text,
            fields @ ("required" | "optional"),
            array,
        ] = types
        else {
            return Err(
                "expected five JSON scalar types, field presence and an array projection".into(),
            );
        };
        let value = |s| crate::signature::value(s, &Default::default());
        Ok(Self {
            null: value(null)?,
            boolean: value(boolean)?,
            integer: value(integer)?,
            number: value(number)?,
            text: value(text)?,
            optional: *fields == "optional",
            array: super::projection::operator(array, &[Kind::Seq], Kind::Type)?,
        })
    }
    fn shape(&self, v: Value) -> Option<Ty> {
        Some(match v {
            Value::Null => self.null.clone(),
            Value::Bool(_) => self.boolean.clone(),
            Value::String(_) => self.text.clone(),
            Value::Number(n) if n.is_i64() => self.integer.clone(),
            Value::Number(_) => self.number.clone(),
            Value::Object(fields) => Record(
                fields
                    .into_iter()
                    .map(|(k, v)| Some((k, (self.shape(v)?, self.optional))))
                    .collect::<Option<_>>()?,
            ),
            Value::Array(items) => {
                let values = items
                    .into_iter()
                    .map(|v| self.shape(v))
                    .collect::<Option<_>>()?;
                self.array
                    .run(vec![Input::Seq(Tuple(values))])
                    .ok()?
                    .ty()
                    .ok()?
            }
        })
    }
    pub(crate) fn decode(&self, text: &str) -> Option<Ty> {
        if !text.is_ascii() || text.len() > 65536 {
            return None;
        }
        let ty = self.shape(serde_json::from_str(text).ok()?)?;
        ty.within_budget().then_some(ty)
    }
}

#[test]
fn nested_shapes_obey_the_declared_projections() {
    let json = JsonTypes::link(&[
        "Undef",
        "Bool",
        "Int",
        "Num",
        "Str",
        "optional",
        "Kataron::Meta::Seq::final_item",
    ])
    .unwrap();
    let Some(Record(fields)) = json.decode(r#"{"field":[2,"end"]}"#) else {
        panic!("missing shape")
    };
    assert_eq!(fields["field"], (Str, true));
    assert!(json.decode("[").is_none());
    assert!(json.decode(&" ".repeat(65537)).is_none());
    assert!(
        JsonTypes::link(&[
            "Undef",
            "Bool",
            "Int",
            "Num",
            "Str",
            "required",
            "Kataron::Meta::Seq::reverse_seq"
        ])
        .is_err()
    );
}

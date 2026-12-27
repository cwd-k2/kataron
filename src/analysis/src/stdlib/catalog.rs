//! Resolved provider contracts, shared by class dispatch and flow analysis.
use super::{projection::Application, signature};
use crate::types::{Effects, Ty, Ty::*};
use std::{collections::BTreeMap, sync::LazyLock};
mod lookup;
/// Scalar context and list binding are independent. Only a unary
/// prototype returns following comma operands to the surrounding list.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ScalarInput {
    First,
    Unary,
}

/// A block prototype followed by a list. The callback sees an aliased $_.
#[derive(Clone, Copy)]
pub enum TopicBlock {
    Selected,
    Predicate,
}
#[derive(Clone, Default)]
pub struct Postcondition {
    pub input: usize,
    pub class: Option<String>,
    pub producer: Option<String>,
}
#[derive(Default)]
pub struct Catalog {
    defaults: BTreeMap<String, Vec<String>>,
    topic_blocks: BTreeMap<String, TopicBlock>,
    scalar_inputs: BTreeMap<String, ScalarInput>,
    methods: Packages<Contract>,
    functions: Packages<Contract>,
    callback_tables: Packages<Callback>,
    listeners: Packages<Callback>,
    parameters: Packages<Vec<String>>,
    fields: Packages<String>,
    predicates: Packages<String>,
    guarded_fields: Packages<Contract>,
    named: Packages<String>,
    injects: BTreeMap<String, String>,
    roles: BTreeMap<String, String>,
    refines: BTreeMap<String, String>,
    non_null: BTreeMap<String, Postcondition>,
    required: BTreeMap<String, Vec<usize>>,
    tags: Packages<Vec<String>>,
}

#[derive(Clone)]
pub struct Callback {
    pub position: usize,
    pub inputs: Vec<Input>,
}

#[derive(Clone)]
pub enum Input {
    Value(Contract),
    Code { returns: Contract },
}

type Packages<V> = BTreeMap<String, BTreeMap<String, V>>;
mod link;
static API: LazyLock<Catalog> =
    LazyLock::new(|| link::catalog(kataron_models::CATALOG).expect("invalid bundled API"));

/// An arity bound applies to positional arguments excluding the invocant.
#[derive(Clone)]
pub struct Contract {
    pub result: Outcome,
    pub minimum: Option<usize>,
}

#[derive(Clone)]
pub enum Outcome {
    Value(Ty),
    Invocant,
    Instance(String),
    Raise(Effects),
    Project(Application),
}

impl Contract {
    pub fn class(&self, owner: &str) -> Option<String> {
        match &self.result {
            Outcome::Invocant => Some(owner.into()),
            Outcome::Instance(class) => Some(class.clone()),
            _ => None,
        }
    }
    pub fn value(
        &self,
        owner: Option<&str>,
        count: usize,
        arg: impl FnMut(usize) -> Option<Ty>,
    ) -> Ty {
        match &self.result {
            Outcome::Value(t) => t.clone(),
            Outcome::Instance(cls) => Object(cls.clone()),
            Outcome::Invocant => owner.map_or(Unknown, |s| Object(s.to_owned())),
            Outcome::Project(f) => f.apply_types(count, &Unknown, arg).unwrap_or(Unknown),
            Outcome::Raise(_) => Unknown,
        }
    }
    pub fn throws(&self) -> bool {
        matches!(self.result, Outcome::Raise(_))
    }

    pub fn accepts_count(&self, count: usize) -> bool {
        self.minimum.is_none_or(|n| count >= n)
    }
    pub fn factory(&self) -> bool {
        matches!(self.result, Outcome::Instance(_)) && self.minimum.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bundled_domains_load_together() {
        LazyLock::force(&API);
    }
}

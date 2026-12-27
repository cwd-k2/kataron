//! Class declarations and generated-method conventions used by the index.
pub mod attributes;
use std::{collections::BTreeMap, sync::Arc};

pub struct Provider {
    pub base: String,
    pub options: Vec<String>,
    pub payload_options: Vec<String>,
    pub accessor: String,
}

#[derive(Clone)]
pub struct RoleOptions {
    pub alias: String,
    pub excludes: String,
}

#[derive(Clone)]
pub struct Attributes {
    pub vocabulary: Arc<attributes::Vocabulary>,
    pub role_options: Option<RoleOptions>,
    // Whether the modifier replaces the result.
    pub modifiers: BTreeMap<String, bool>,
    pub named_constraints: bool,
    pub initializer: String,
    pub argument_builder: String,
    pub declaration: String,
    pub parent: String,
    pub compose: String,
    pub require: String,
    pub role: bool,
}

#[derive(Default)]
pub struct Providers {
    /// Literal arguments configure these providers without naming exports.
    pub configured_defaults: std::collections::BTreeSet<String>,
    pub attributes: BTreeMap<String, Attributes>,
    pub objects: BTreeMap<String, Provider>,
    pub hash_base: Vec<String>,
    pub accessors: Vec<String>,
    pub builders: Vec<Builder>,
}

pub struct Builder {
    pub provider: String,
    pub methods: Vec<String>,
    pub names: Names,
}

pub enum Names {
    First,
    AfterGroup,
}
pub fn class_name(name: &str) -> bool {
    name.split("::").all(|part| {
        part.starts_with(|c: char| c.is_alphabetic() || c == '_')
            && part.chars().all(|c| c.is_alphanumeric() || c == '_')
    })
}

//! Class declarations and generated-method conventions used by the index.
pub mod attributes;
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provider {
    pub base: String,
    pub options: Vec<String>,
    #[serde(default)]
    pub payload_options: Vec<String>,
    pub accessor: String,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleOptions {
    pub alias: String,
    pub excludes: String,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attributes {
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
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FunctionBuilder {
    pub declaration: String,
    pub name: usize,
    pub parameters: usize,
    pub returns: String,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Providers {
    pub function_builders: BTreeMap<String, FunctionBuilder>,
    /// Literal arguments configure these providers without naming exports.
    pub configured_defaults: std::collections::BTreeSet<String>,
    pub attributes: BTreeMap<String, Attributes>,
    pub objects: BTreeMap<String, Provider>,
    pub hash_base: Vec<String>,
    pub accessors: Vec<String>,
    pub builders: Vec<Builder>,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Builder {
    pub provider: String,
    pub methods: Vec<String>,
    pub names: Names,
}
#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Names {
    First,
    AfterGroup,
}
pub static PROVIDERS: LazyLock<Providers> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../ext/models/providers.json"))
        .expect("bundled class providers")
});

pub fn class_name(name: &str) -> bool {
    name.split("::").all(|part| {
        part.starts_with(|c: char| c.is_alphabetic() || c == '_')
            && part.chars().all(|c| c.is_alphanumeric() || c == '_')
    })
}

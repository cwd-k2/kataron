//! Class declarations and generated-method conventions used by the index.
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Provider {
    pub(super) base: String,
    pub(super) options: Vec<String>,
    pub(super) accessor: String,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Providers {
    pub(super) objects: BTreeMap<String, Provider>,
    pub(super) hash_base: Vec<String>,
    pub(super) accessors: Vec<String>,
    pub(super) builders: Vec<Builder>,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Builder {
    pub(super) provider: String,
    pub(super) methods: Vec<String>,
    pub(super) names: Names,
}
#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Names {
    First,
    AfterGroup,
}
pub(super) static PROVIDERS: LazyLock<Providers> = LazyLock::new(|| {
    serde_json::from_str(include_str!("providers.json")).expect("bundled class providers")
});

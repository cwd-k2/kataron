mod annotations;
pub(crate) mod contract;
mod lexical;
pub use annotations::Annotations;
pub(crate) mod classes;
mod generated;
pub(crate) mod hierarchy;
pub(crate) mod interfaces;
pub(crate) mod lookup;
pub(crate) mod objects;
mod scopes;
use kataron_models::providers;

pub(crate) mod dictionary;
pub(crate) mod imports;
use crate::{
    Location, Report, extension, signature,
    syntax::Expr,
    types::{Definition, Names, Sig, Ty::*},
};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Instance {
    Fixed(String),
    Invocant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Accessor {
    FieldKey(String),
    ClassConstant(String),
    Fluent,
    Property,
    Read,
    Write,
    ReadOnlySetter,
    Constructor,
    Group(String),
}
pub(crate) mod results;
pub(crate) use results::{ArgumentKind, Demand, Operation, Projection, ResultSource, Step};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Tag {
    pub input: usize,
    pub values: Vec<String>,
}
// Text use is an observation, never a signature or a proof premise.
// Perl may stringify a reference instead of rejecting it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum TextUse {
    Builtin(&'static str),
    Pattern,
    FileTest,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Demands {
    pub forwards_contract: bool,
    pub record: Option<Box<results::RecordReads>>,
    pub interpolation: std::collections::BTreeSet<usize>,
    pub text: std::collections::BTreeSet<(usize, TextUse)>,
    pub calls: std::collections::BTreeSet<Demand>,
    pub numeric: std::collections::BTreeSet<(Tag, usize)>,
}
/// Ordered by strength so the minimum is the evidence shared at a join.
/// This supports arithmetic, never a subtype judgment or runtime elision.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum NumericUse {
    #[default]
    Unknown,
    IfNonempty,
    Always,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Function {
    pub demands: Demands,
    pub result_source: Option<ResultSource>,
    pub numeric_result: NumericUse,
    pub generated: Option<Accessor>,
    pub instance: Option<Instance>,
    pub widened: bool,
    pub mutates: std::collections::BTreeSet<usize>,
    pub def: Location,
    pub parameters: Vec<String>,
    pub sig: Sig,
    pub minimum: usize,
    pub variadic: bool,
    pub annotated: bool,
    pub explicit_effects: bool,
}
pub fn dictionary_key(ty: &crate::types::Ty) -> String {
    format!("#impl:{ty:?}")
}
pub(crate) type Index = BTreeMap<String, Function>;
pub(crate) use crate::source::{params, qualify};
mod bindings;
pub(crate) mod infer;
mod link;
pub(crate) use bindings::{Bindings, bind, declarations};
pub(crate) use link::link;
/// Owned inputs and results of interpreting annotations. Independent of
/// syntax node addresses, solver state, generated members and call edges.
pub(crate) struct Explicit {
    pub packages: BTreeMap<String, Names>,
    pub annotations: Annotations,
}
#[derive(Clone)]
pub(crate) struct Scope<'a> {
    pub sites: Vec<(&'a str, Expr<'a>)>,
    pub explicit: std::sync::Arc<Explicit>,
    pub layouts: std::sync::Arc<classes::Layouts>,
    pub blocked: std::collections::BTreeSet<(usize, String)>,
    pub hierarchy: std::sync::Arc<hierarchy::Hierarchy>,
    pub defaults: std::sync::Arc<BTreeMap<String, Vec<String>>>,
    pub compositions: std::collections::BTreeSet<usize>,
    pub attributes: BTreeMap<usize, classes::Attribute<'a>>,
    pub projected: std::collections::BTreeSet<usize>,
    pub rules: &'a crate::rules::Rules,
}

/// Synthetic symbols have separate namespaces. Only the index serializes
/// them into the same dependency keys used for ordinary source lookups.
pub(crate) enum MemberKey<'a> {
    Method(&'a str, &'a str),
    Named(&'a str),
}
impl MemberKey<'_> {
    fn method_parts(key: &str) -> Option<(&str, &str)> {
        let qualified = key.strip_prefix("#method:").unwrap_or(key);
        if qualified.starts_with('#') {
            return None;
        }
        qualified.rsplit_once("::")
    }
    pub(crate) fn key(self) -> String {
        match self {
            Self::Method(owner, name) => format!("#method:{owner}::{name}"),
            Self::Named(qualified) => format!("#named:{qualified}"),
        }
    }
}

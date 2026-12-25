//! Decode the bundled manifests once. No source or flow state is needed.
use kataron_types::{Ty, Ty::*};
use std::{collections::BTreeMap, sync::LazyLock};
#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Model {
    Options,
    DecodeJson,
    EncodeJson,
    NewCodec,
    NewFile,
    Position,
    Reposition,
    EndOfFile,
    CloseFile,
    PathJoin,
    PathDirectory,
    PathTest,
    PathSplit,
    PathParts,
    PathTriple,
    PathConstant,
    PathTemp,
    PathUnary,
    PathRelative,
}
#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Behavior {
    Throw,
    Warn,
    Stringify,
    NumericGuard,
    ClassName,
    TimeOfDay,
    Address,
    Weaken,
    Predicate,
}

impl Model {
    pub fn arity(self) -> (usize, usize) {
        use Model::*;
        match self {
            Options => (0, usize::MAX),
            DecodeJson | EncodeJson | PathUnary => (1, 1),
            PathJoin | PathDirectory => (0, usize::MAX),
            PathTest | PathParts => (1, 1),
            NewCodec => (0, 0),
            NewFile => (0, 3),
            Position | EndOfFile | CloseFile => (0, 0),
            Reposition => (2, 2),
            PathTriple => (3, 3),
            PathConstant | PathTemp => (0, 0),
            PathRelative | PathSplit => (1, 2),
        }
    }
}
#[derive(Clone, serde::Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Postcondition {
    pub input: usize,
    pub class: Option<String>,
    pub producer: Option<String>,
}
#[derive(serde::Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Catalog {
    pub defaults: BTreeMap<String, Vec<String>>,
    pub behaviors: BTreeMap<String, Behavior>,
    pub function_models: BTreeMap<String, Model>,
    pub method_models: BTreeMap<String, Model>,
    pub methods: Packages<Contract>,
    pub functions: Packages<Contract>,
    pub callback_tables: Packages<Callback>,
    pub listeners: Packages<Callback>,
    pub parameters: Packages<Vec<String>>,
    pub fields: Packages<String>,
    pub predicates: Packages<String>,
    pub guarded_fields: Packages<Contract>,
    pub named: Packages<String>,
    pub injects: BTreeMap<String, String>,
    pub roles: BTreeMap<String, String>,
    pub refines: BTreeMap<String, String>,
    pub non_null: BTreeMap<String, Postcondition>,
    pub required: BTreeMap<String, Vec<usize>>,
    pub tags: Packages<Vec<String>>,
    pub builtins: BTreeMap<String, Contract>,
}

#[derive(Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Callback {
    pub position: usize,
    pub inputs: Vec<Input>,
}

#[derive(Clone, serde::Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Input {
    Value(Contract),
    Code { returns: Contract },
}

fn expand<V: Clone>(into: &mut BTreeMap<String, V>, groups: BTreeMap<String, V>) {
    for (names, value) in groups {
        for name in names.split_whitespace() {
            assert!(
                into.insert(name.into(), value.clone()).is_none(),
                "duplicate API entry {name}"
            );
        }
    }
}
type Packages<V> = BTreeMap<String, BTreeMap<String, V>>;
fn merge<V: Clone>(into: &mut Packages<V>, groups: Packages<V>) {
    for (package, entries) in groups {
        expand(into.entry(package).or_default(), entries);
    }
}
pub static API: LazyLock<Catalog> = LazyLock::new(|| {
    let mut api = Catalog::default();
    for data in [
        include_str!("../../../ext/models/core.json"),
        include_str!("../../../ext/models/web.json"),
        include_str!("../../../ext/models/testing.json"),
        include_str!("../../../ext/models/database.json"),
        include_str!("../../../ext/models/types.json"),
    ] {
        let spec: Catalog = serde_json::from_str(data).expect("bundled interface");
        expand(&mut api.defaults, spec.defaults);
        expand(&mut api.behaviors, spec.behaviors);
        expand(&mut api.function_models, spec.function_models);
        expand(&mut api.method_models, spec.method_models);
        merge(&mut api.callback_tables, spec.callback_tables);
        merge(&mut api.listeners, spec.listeners);
        merge(&mut api.fields, spec.fields);
        merge(&mut api.predicates, spec.predicates);
        merge(&mut api.guarded_fields, spec.guarded_fields);
        merge(&mut api.named, spec.named);
        merge(&mut api.methods, spec.methods);
        merge(&mut api.functions, spec.functions);
        merge(&mut api.parameters, spec.parameters);
        merge(&mut api.tags, spec.tags);
        expand(&mut api.builtins, spec.builtins);
        expand(&mut api.injects, spec.injects);
        expand(&mut api.roles, spec.roles);
        expand(&mut api.refines, spec.refines);
        expand(&mut api.non_null, spec.non_null);
        expand(&mut api.required, spec.required);
    }
    api
});

/// An arity bound applies to positional arguments excluding the invocant.
#[derive(Clone, serde::Deserialize)]
#[serde(try_from = "String")]
pub struct Contract {
    pub result: Outcome,
    pub minimum: Option<usize>,
}

#[derive(Clone)]
pub enum Outcome {
    Value(Ty),
    Invocant,
    Instance(String),
    Throws,
    Header,
    CheckedInstance,
}

impl Contract {
    pub fn class(&self, owner: &str) -> Option<String> {
        match &self.result {
            Outcome::Invocant => Some(owner.into()),
            Outcome::Instance(class) => Some(class.clone()),
            _ => None,
        }
    }
    pub fn value(&self, owner: Option<&str>, count: usize, first: Option<Ty>) -> Ty {
        match &self.result {
            Outcome::Value(t) => t.clone(),
            Outcome::Instance(cls) => Object(cls.clone()),
            Outcome::Invocant => owner.map_or(Unknown, |s| Object(s.to_owned())),
            Outcome::Header if count == 0 => Str.nullable(),
            Outcome::CheckedInstance => first.map_or(Unknown, Ty::nullable),
            _ => Unknown,
        }
    }

    pub fn accepts_count(&self, count: usize) -> bool {
        self.minimum.is_none_or(|n| count >= n)
    }
    pub fn factory(&self) -> bool {
        matches!(self.result, Outcome::Instance(_)) && self.minimum.is_none()
    }
    pub fn throws(&self) -> bool {
        matches!(self.result, Outcome::Throws)
    }
}

impl TryFrom<String> for Contract {
    type Error = String;

    fn try_from(raw: String) -> Result<Self, String> {
        let (name, minimum) = match raw.split_once('/') {
            Some((name, n)) => (
                name,
                Some(
                    n.parse::<usize>()
                        .map_err(|_| format!("invalid minimum arity in {raw}"))?,
                ),
            ),
            None => (raw.as_str(), None),
        };
        let result = match name {
            "Self" => Outcome::Invocant,
            "Never" => Outcome::Throws,
            "Header" => Outcome::Header,
            "CheckedInstance" => Outcome::CheckedInstance,
            _ if name.starts_with('@') && crate::providers::class_name(&name[1..]) => {
                Outcome::Instance(name[1..].to_owned())
            }
            _ => Outcome::Value(
                fixed_result(name).ok_or_else(|| format!("invalid interface result {raw}"))?,
            ),
        };
        Ok(Self { result, minimum })
    }
}

fn fixed_result(name: &str) -> Option<Ty> {
    Some(match name {
        "Scalar" => Unknown,
        "DirectoryEntries" => kataron_types::contexts(Str.nullable(), Str.array()),
        "TimeOfDay" => kataron_types::contexts(Num, Tuple(vec![Int, Int])),
        "StringList" => kataron_types::contexts(Int, Str.array()),
        "Strings" => kataron_types::contexts(Str, Str.array()),
        "Str" => Str,
        "Str?" => Str.nullable(),
        "Int" => Int,
        "Int?" => Int.nullable(),
        "Num" => Num,
        "Num?" => Num.nullable(),
        "Bool" | "Diagnostic" => Bool,
        "Void" => Void,
        "Install" => Undef,
        "Code" | "Code?" => {
            let code = Ty::open_code();
            if name == "Code?" {
                code.nullable()
            } else {
                code
            }
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bundled_domains_load_together() {
        let _ = LazyLock::force(&API);
        let _ = LazyLock::force(&crate::providers::PROVIDERS);
    }
    #[test]
    fn invalid_interfaces_fail_while_loading_the_manifest() {
        for bad in ["@", "@Bad:", "Other", "Num/", "Str/-1", "Str/2/1"] {
            assert!(Contract::try_from(bad.to_string()).is_err(), "{bad}");
        }
        let spec = Contract::try_from("@Local::Object/2".to_string()).unwrap();
        assert!(!spec.factory());
        assert!(!spec.accepts_count(1));
        assert!(spec.accepts_count(2));
    }
}

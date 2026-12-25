//! Decode the bundled manifests once. No source or flow state is needed.
use super::*;
use std::sync::LazyLock;

#[derive(serde::Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Postcondition {
    pub(super) input: usize,
    pub(super) class: Option<String>,
    pub(super) producer: Option<String>,
}
#[derive(serde::Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Catalog {
    pub(super) defaults: BTreeMap<String, Vec<String>>,
    pub(super) behaviors: BTreeMap<String, external::Behavior>,
    pub(super) function_models: BTreeMap<String, library::Model>,
    pub(super) method_models: BTreeMap<String, library::Model>,
    pub(super) methods: Packages<Contract>,
    pub(super) functions: Packages<Contract>,
    pub(super) callback_tables: Packages<Callback>,
    pub(super) listeners: Packages<Callback>,
    pub(super) parameters: Packages<Vec<String>>,
    pub(super) fields: Packages<String>,
    pub(super) predicates: Packages<String>,
    pub(super) guarded_fields: Packages<Contract>,
    pub(super) named: Packages<String>,
    pub(super) injects: BTreeMap<String, String>,
    pub(super) roles: BTreeMap<String, String>,
    pub(super) refines: BTreeMap<String, String>,
    pub(super) non_null: BTreeMap<String, Postcondition>,
    pub(super) required: BTreeMap<String, Vec<usize>>,
    pub(super) tags: Packages<Vec<String>>,
    pub(super) builtins: BTreeMap<String, Contract>,
}

#[derive(Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Callback {
    pub(super) position: usize,
    pub(super) inputs: Vec<Input>,
}

#[derive(Clone, serde::Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(super) enum Input {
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
pub(super) static API: LazyLock<Catalog> = LazyLock::new(|| {
    let mut api = Catalog::default();
    for data in [
        include_str!("core.json"),
        include_str!("web.json"),
        include_str!("testing.json"),
        include_str!("database.json"),
        include_str!("types.json"),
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
        api.injects.extend(spec.injects);
        api.roles.extend(spec.roles);
        api.refines.extend(spec.refines);
        api.non_null.extend(spec.non_null);
        api.required.extend(spec.required);
    }
    api
});

/// An arity bound applies to positional arguments excluding the invocant.
#[derive(Clone, serde::Deserialize)]
#[serde(try_from = "String")]
pub(in crate::check::call) struct Contract {
    pub(super) result: Outcome,
    pub(super) minimum: Option<usize>,
}

#[derive(Clone)]
pub(super) enum Outcome {
    Value(Ty),
    Invocant,
    Instance(String),
    Throws,
    Header,
    CheckedInstance,
}

impl Contract {
    pub(in crate::check::call) fn accepts_count(&self, count: usize) -> bool {
        self.minimum.is_none_or(|n| count >= n)
    }
    pub(in crate::check::call) fn factory(&self) -> bool {
        matches!(self.result, Outcome::Instance(_)) && self.minimum.is_none()
    }
    pub(in crate::check::call) fn throws(&self) -> bool {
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
            _ if name.starts_with('@') && index::hierarchy::class_name(&name[1..]) => {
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
        "DirectoryEntries" => builtins::contexts(Str.nullable(), Str.array()),
        "TimeOfDay" => builtins::contexts(Num, Tuple(vec![Int, Int])),
        "StringList" => builtins::contexts(Int, Str.array()),
        "Strings" => builtins::contexts(Str, Str.array()),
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

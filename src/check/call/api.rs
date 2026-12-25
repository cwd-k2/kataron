//! Read-only interface facts. External routines and generated methods have
//! no assumed purity. An object result describes dispatch, independently
//! of the concrete storage hidden by the implementation.
use super::*;
use index::Instance;
use std::sync::LazyLock;

#[derive(serde::Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Postcondition {
    input: usize,
    class: Option<String>,
    producer: Option<String>,
}
#[derive(serde::Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Catalog {
    methods: Packages<String>,
    functions: Packages<String>,
    parameters: Packages<Vec<String>>,
    fields: Packages<String>,
    named: Packages<String>,
    injects: BTreeMap<String, String>,
    roles: BTreeMap<String, String>,
    refines: BTreeMap<String, String>,
    non_null: BTreeMap<String, Postcondition>,
    required: BTreeMap<String, Vec<usize>>,
    tags: Packages<Vec<String>>,
    builtins: BTreeMap<String, String>,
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
static API: LazyLock<Catalog> = LazyLock::new(|| {
    let mut api = Catalog::default();
    for data in [
        include_str!("../../../definitions/api/core.json"),
        include_str!("../../../definitions/api/web.json"),
        include_str!("../../../definitions/api/testing.json"),
        include_str!("../../../definitions/api/database.json"),
        include_str!("../../../definitions/api/types.json"),
    ] {
        let spec: Catalog = serde_json::from_str(data).expect("bundled interface");
        merge(&mut api.fields, spec.fields);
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
pub(in crate::check) fn imports<'a>(module: &str, name: &'a str) -> Vec<&'a str> {
    if let Some(group) = API.tags.get(module).and_then(|d| d.get(name)) {
        return group.iter().map(String::as_str).collect();
    }
    vec![name]
}
pub(super) fn builtin(name: &str) -> Option<&'static str> {
    API.builtins.get(name).map(String::as_str)
}
fn role(class: &str) -> Option<&'static str> {
    let (group, path) = class.split_once("::")?;
    let (_, leaf) = path.rsplit_once("::")?;
    API.roles
        .get(&format!("{group}::*::{leaf}"))
        .map(String::as_str)
}
pub(super) fn function(key: &str) -> Option<&'static str> {
    let (package, name) = key.rsplit_once("::")?;
    API.functions.get(package)?.get(name).map(String::as_str)
}
impl Check<'_> {
    pub(in crate::check) fn import_instance(&mut self, stmt: Expr<'_>) {
        if let Some(class) = API.injects.get(stmt.get("module"))
            && let Some(arg) = stmt.children().get(1)
            && let Some(var) = arg
                .list()
                .first()
                .and_then(|n| n.first())
                .filter(|v| v.kind() == "scalar")
            && let Some(slot) = self.env.get_mut(&self.program.binding(var))
        {
            slot.shape = Some(std::sync::Arc::new(relations::Shape::Instance(
                Instance::Fixed(class.clone()),
            )));
            slot.current = Unknown;
        }
    }
    pub(super) fn field_class(&self, site: Expr<'_>) -> Option<Instance> {
        let base = site.first()?;
        let key = crate::extension::literal(site.field("key")?)?;
        let class = if base.kind() != "container_variable" {
            let owner = self.receiver(base, &Unknown)?;
            self.hierarchy
                .lineage(&owner)
                .find_map(|c| API.fields.get(c)?.get(key))
                .or_else(|| API.fields.get(role(&owner)?)?.get(key))?
        } else {
            let slot = self.env.get(&self.element_binding(site, base))?;
            if !self.body.named_inputs.contains(&slot.def.start)
                || self.body.writes.contains(&slot.def.start)
            {
                return None;
            }
            API.named
                .get(&qualify(&self.pkg, &self.body.routine))?
                .get(key)?
        };
        Some(Instance::Fixed(class.clone()))
    }
    // These are positional conventions of library callbacks. Do not
    // associate a class with the spelling of a user's lexical variable.
    pub(in crate::check) fn input_classes(&self, name: &str) -> &'static [String] {
        self.hierarchy
            .lineage(&self.pkg)
            .find_map(|class| API.parameters.get(class)?.get(name))
            .map_or(&[], Vec::as_slice)
    }
    pub(in crate::check) fn known_function(&self, name: &str) -> bool {
        builtin(name).is_some()
            || self.imports.get(name).map_or_else(
                || function(&qualify(&self.pkg, name)).is_some(),
                |k| function(k).is_some(),
            )
    }
    pub(super) fn api_method(&self, class: &str, method: &str) -> Option<&'static str> {
        let parent = method.strip_prefix("SUPER::");
        self.hierarchy
            .lineage(class)
            .skip(usize::from(parent.is_some()))
            .find_map(|pkg| {
                API.methods
                    .get(pkg)?
                    .get(parent.unwrap_or(method))
                    .map(String::as_str)
            })
            .or_else(|| {
                API.methods
                    .get(role(class)?)?
                    .get(parent.unwrap_or(method))
                    .map(String::as_str)
            })
    }
    pub(super) fn interface_result(
        &mut self,
        site: Expr<'_>,
        spec: &str,
        params: &[(Expr<'_>, Ty)],
        dispatch: Option<&str>,
        storage: Option<&Ty>,
        spread: bool,
    ) -> Option<Ty> {
        let (result, min) = spec.split_once('/').map_or((spec, None), |(v, m)| {
            (v, Some(m.parse::<usize>().expect("arity")))
        });
        if storage.is_none()
            && let Some(min) = min
            && params.len() < min
        {
            if spread {
                return None;
            }
            self.out.emit(
                site.span(),
                "ArityMismatch",
                format!("expected at least {min} arguments, got {}", params.len()),
            );
        }
        let receiver = site.field("invocant");
        let class = match result {
            "Self" => receiver
                .and_then(|v| self.instance(v))
                .or_else(|| dispatch.map(|s| Instance::Fixed(s.to_owned()))),
            _ => result
                .strip_prefix('@')
                .map(|s| Instance::Fixed(s.to_owned())),
        };
        if let Some(target) = class
            && !self
                .body
                .instances
                .contains_key(&(site.span().start, site.span().end))
        {
            self.remember_instance(site, target);
        }
        if let Some(ty) = storage {
            return Some(ty.clone());
        }
        self.body.uncertain = true;
        Some(match result {
            "DirectoryEntries" => builtins::contexts(Str.nullable(), Str.array()),
            "TimeOfDay" => builtins::contexts(Num, Tuple(vec![Int, Int])),
            "Str" => Str,
            "Str?" => Str.nullable(),
            "Int" => Int,
            "Int?" => Int.nullable(),
            "Num" => Num,
            "Num?" => Num.nullable(),
            "Bool" => Bool,
            "Void" => Void,
            "Never" => {
                self.observe(site, "throw", &Effects::label("Exn"));
                Never
            }
            "Install" => Undef,
            "Header" if params.is_empty() => Str.nullable(),
            "Header" => Unknown,
            "Diagnostic" => Bool,
            "CheckedInstance" => params
                .first()
                .map_or(Unknown, |(_, t)| t.clone().nullable()),
            "Code" | "Code?" => {
                let code = Fn(Box::new(crate::types::Sig {
                    vars: vec![],
                    args: vec![],
                    implicit_args: true,
                    ret: Unknown,
                    requires: vec![],
                    effects: None,
                }));
                if result == "Code?" {
                    code.nullable()
                } else {
                    code
                }
            }
            "Self" | "Scalar" => Unknown,
            _ if result.starts_with('@') => Unknown,
            other => panic!("invalid interface result {other}"),
        })
    }
}

impl Check<'_> {
    pub(in crate::check) fn class_guard(&mut self, cond: Expr<'_>) {
        let name = cond.get("function");
        let Some(key) = self
            .imports
            .get(name)
            .map(String::as_str)
            .or_else(|| name.contains("::").then_some(name))
        else {
            return;
        };
        if let Some(class) = API.refines.get(key)
            && !self.idx.get(key).is_some_and(|f| f.annotated)
            && let Some(arg) = cond.field("arguments").filter(|n| n.kind() == "scalar")
            && let Some(slot) = self.env.get_mut(&self.program.binding(arg))
        {
            slot.shape = Some(std::sync::Arc::new(relations::Shape::Instance(
                Instance::Fixed(class.clone()),
            )));
        }
    }

    // A declared postcondition can remove undef only on its specified
    // domain. It neither manufactures a result nor affects overrides.
    pub(super) fn apply_postconditions(
        &mut self,
        site: Expr<'_>,
        class: &str,
        name: &str,
        args: &[(Expr<'_>, Ty)],
        ret: &mut Ty,
    ) {
        let key = qualify(class, name);
        if let Some(required) = API.required.get(&key) {
            for &i in required {
                if args.get(i).is_none_or(|(_, t)| *t == Undef) {
                    self.out.emit(
                        site.span(),
                        "TypeMismatch",
                        format!("{name} requires defined argument {i}"),
                    );
                }
            }
        }
        let Some(rule) = API.non_null.get(&key) else {
            return;
        };
        let Some((arg, actual)) = args.get(rule.input) else {
            return;
        };
        if *actual == Undef {
            return;
        }
        if let Some(expected) = &rule.class
            && self.instance(*arg).is_none_or(|inst| match inst {
                Instance::Fixed(pkg) => pkg != *expected,
                Instance::Invocant => self.pkg != *expected,
            })
        {
            return;
        }
        if let Some(producer) = &rule.producer {
            let Some(owner) = arg
                .field("invocant")
                .and_then(|v| self.receiver(v, &Unknown))
            else {
                return;
            };
            if qualify(&owner, arg.get("method")) != *producer
                || arg.field("arguments").is_some_and(|a| !a.list().is_empty())
                || self.idx.get(producer).is_some_and(|f| f.annotated)
            {
                return;
            }
        }
        if matches!(ret,Union(arms) if arms.contains(&Undef)) {
            *ret = ret.defined();
        }
    }
}

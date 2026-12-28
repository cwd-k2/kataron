//! Lower the embedded .pt files once, with the same parser and type algebra
//! as project interfaces. No Perl interpreter, filesystem or project scope.
pub(crate) mod api;
pub(crate) mod catalog;
pub(crate) mod dispatch;
pub(crate) mod environment;
mod json;
pub(crate) mod layout;
mod projection;
pub(crate) mod providers;
use projection::{Edit, IndexDefault};
mod rules;
#[cfg(test)]
mod tests;
use crate::{
    Document, signature, source,
    types::reduction::Function,
    types::{Effects, Names, Sig, Ty},
};
use std::{
    collections::BTreeMap,
    sync::{Arc, LazyLock},
};

// Exactly one input convention per call. Subsequent steps consume values
// and evidence, never Perl expressions with unevaluated side effects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Evaluation {
    #[default]
    Arguments,
    TextList,
    Probe {
        defined: bool,
    },
    ReferenceKind,
    MeasureText,
    Inputs {
        list: bool,
    },
    EditText,
    List,
    Container,
    Delete(&'static Function),
    Insert {
        front: bool,
        combine: &'static Function,
    },
    Remove(Removal),
    Array,
    Sentinel(&'static str),
    Label,
    Location(&'static Function),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Removal {
    pub front: bool,
    pub local: &'static str,
    pub global: &'static str,
    pub item: &'static Function,
    pub remaining: &'static Function,
}

#[derive(Clone, Debug)]
pub(crate) struct Format {
    count: &'static Function,
    threshold: &'static Function,
    advance: &'static Function,
}

#[derive(Clone, Debug)]
pub(crate) struct Field {
    pub ty: Ty,
    pub width: usize,
    pub format: Format,
    pub modifiers: &'static str,
}
#[derive(Clone, Debug, Default)]
pub(crate) struct Alphabet {
    pub fields: BTreeMap<char, Field>,
    pub grammar: Option<(char, char, char)>,
}

#[derive(Clone, Debug)]
pub(crate) enum Projection {
    Measured,
    Computed(&'static Function),
    Declared,
}
#[derive(Clone, Copy, Debug)]
pub(crate) enum SiteInput {
    Arity,
    Inside,
    LocalFrame,
    Fresh(usize),
    Arguments(usize),
    FirstOrTopic,
    Result,
    List,
    Integer(usize),
    Minimum(usize),
}
pub(crate) type SiteFunction = projection::Application<SiteInput>;
#[derive(Clone, Debug)]
pub(crate) enum Step {
    Project(SiteFunction),
    ListResult(SiteFunction),
    Minimum(SiteFunction),
    EffectWhen(SiteFunction, Effects, Option<usize>),
    Transform(&'static Function),
    Bind(&'static str, bool),
    PreserveRecords,
    OnPair,
    Scan(Arc<Alphabet>, usize, usize),
    Context(Projection),
    Singleton,
    TextPath,
    Cache(&'static str, Ty),
    ProjectOnHit(SiteFunction),
    SuccessFields(&'static Function),
    SuccessOnHit,
}

#[derive(Clone, Default)]
pub(crate) struct Partition {
    pub pattern: usize,
    pub source: usize,
    pub decimal: Option<&'static str>,
    pub exponents: Vec<&'static str>,
}

#[derive(Clone)]
pub(crate) struct Pairs {
    pub separators: &'static str,
    pub punctuation: &'static str,
    pub default: Ty,
    pub suffixes: BTreeMap<&'static str, Ty>,
}

#[derive(Clone)]
pub(crate) struct Output {
    pub possible: bool,
    pub ty: Ty,
    pub defined_on_true: bool,
}

#[derive(Clone, Default)]
pub(crate) struct Inputs {
    pub outputs: BTreeMap<usize, Output>,
    pub bare: Option<usize>,
    pub reference: Option<usize>,
    pub class: Option<usize>,
    pub tag: Option<usize>,
    pub instance: Option<usize>,
}

#[derive(Clone, Default)]
pub(crate) struct Plan {
    pub eval: Evaluation,
    pub edit: Option<Edit>,
    pub inputs: Inputs,
    pub pairs: Option<Pairs>,
    pub steps: Vec<Step>,
    pub text: Option<usize>,
    pub test_context: bool,
    pub single_value: bool,
    pub partition: Option<Partition>,
    pub numeric_literal: Option<(usize, Vec<&'static str>)>,
    pub key_sequence: bool,
    pub declared_when: Option<SiteFunction>,
    pub terminate: bool,
    pub core_only: bool,
    pub weak: bool,
}

#[derive(Clone)]
pub(crate) struct Builtin {
    pub name: &'static str,
    pub sig: Sig,
    pub min: usize,
    pub max: Option<usize>,
    pub plan: Plan,
}

type Library = BTreeMap<String, Builtin>;
static LIB: LazyLock<Library> = LazyLock::new(|| {
    let mut library = Library::new();
    for source in kataron_models::STANDARD_LIBRARY {
        load(source, &mut library).expect("invalid embedded Kataron interface");
    }
    for source in kataron_models::MODULE_INTERFACES {
        let mut entries = Library::new();
        let package = load(source, &mut entries).expect("invalid module interface");
        for (name, spec) in entries {
            let key = format!("{package}::{name}");
            assert!(
                library.insert(key.clone(), spec).is_none(),
                "duplicate contract {key}"
            );
        }
    }
    rules::standard(&mut library).expect("invalid standard rules");
    library
});

pub(crate) fn lookup(name: &str) -> Option<&'static Builtin> {
    if name.contains("::") {
        return None;
    }
    LIB.get(name)
}

pub(crate) fn module(key: &str) -> Option<&'static Builtin> {
    if !key.contains("::") {
        return None;
    }
    LIB.get(key)
}

pub(crate) fn candidate(name: &str) -> Option<&'static Builtin> {
    lookup(name.strip_prefix("CORE::").unwrap_or(name))
}

impl crate::ir::Op<'_> {
    pub(crate) fn evaluation(self) -> Option<Evaluation> {
        let name = match self {
            Self::Builtin(name) => name,
            Self::Call(name) => name.strip_prefix("CORE::")?,
            _ => return None,
        };
        candidate(name).map(|b| b.plan.eval)
    }
}

// Structural passes run before name resolution. They conservatively
// invalidate facts for potential writes and never establish a result type.
pub(crate) fn array_write(name: &str, growth_only: bool) -> bool {
    let Some(b) = candidate(name) else {
        return false;
    };
    match b.plan.eval {
        Evaluation::Insert { .. } | Evaluation::Array => true,
        Evaluation::Remove(_) => !growth_only,
        _ => false,
    }
}

fn load(source: &'static str, lib: &mut Library) -> Result<&'static str, String> {
    let mut package = None;
    let doc = Document::new(source.into());
    let root = doc.root();
    let report = crate::workspace::validate_interface(&doc);
    if !report.issues().is_empty() {
        return Err(format!("{:?}", report.issues()));
    }
    let names = Names::new();
    for item in root.children() {
        match item.kind() {
            "package_statement" => {
                package = Some(&source[item.field("name").ok_or("missing package")?.span()])
            }
            "subroutine_declaration_statement" => {
                let name = &source[item.field("name").ok_or("missing name")?.span()];
                let header = item
                    .header()
                    .ok_or_else(|| format!("untyped builtin {name}"))?;
                if header.effects.is_none() || item.child("block").is_some() {
                    return Err(format!(
                        "expected a declaration with explicit effects for {name}"
                    ));
                }
                let sig = signature::contract::signature(header, &names, &[], true)
                    .map_err(|e| format!("{name}: {e}"))?;
                let params = source::params(item);
                if params.len() != sig.args.len() {
                    return Err(format!("invalid parameters for {name}"));
                }
                let min = params
                    .iter()
                    .take_while(|p| p.kind() == "mandatory_parameter")
                    .count();
                let max = params
                    .last()
                    .is_none_or(|p| p.kind() != "slurpy_parameter")
                    .then_some(params.len());
                insert(lib, name, sig, min, max)?;
            }
            _ => {
                return Err(format!(
                    "unexpected standard library statement {}",
                    item.text()
                ));
            }
        }
    }
    package.ok_or_else(|| "missing package".into())
}

fn insert(
    lib: &mut Library,
    name: &'static str,
    sig: Sig,
    min: usize,
    max: Option<usize>,
) -> Result<(), String> {
    let entry = Builtin {
        name,
        sig,
        min,
        max,
        plan: Plan::default(),
    };
    if lib.contains_key(name) {
        return Err(format!("duplicate builtin {name}"));
    }
    lib.insert(name.into(), entry);
    Ok(())
}

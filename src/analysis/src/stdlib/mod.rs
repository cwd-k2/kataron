//! Lower the embedded .pt files once, with the same parser and type algebra
//! as project interfaces. No Perl interpreter, filesystem or project scope.
pub(crate) mod api;
pub(crate) mod catalog;
pub(crate) mod dispatch;
pub(crate) mod environment;
mod json;
pub(crate) mod layout;
pub(crate) mod policy;
mod projection;
use policy::Policy;
pub(crate) mod providers;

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

// Facts describe what a successful call means for subsequent control flow.
// They never cause another evaluation of the arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fact {
    Probe { defined: bool },
    ReferenceKind,
    TextLength,
}

// Exactly one input convention per call. Subsequent steps consume values
// and evidence, never Perl expressions with unevaluated side effects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Evaluation<'a> {
    #[default]
    Arguments,
    TextList,
    Operand {
        slot: bool,
    },
    Inputs {
        list: bool,
    },
    EditText,
    List,
    Container,
    Delete(&'static Function),
    Edit(Edit<'a>),
    Sentinel(&'a str),
    Label,
    Location(&'static Function),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Edit<'a> {
    pub projection: &'static Function,
    pub inputs: EditInputs<'a>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditInputs<'a> {
    Variadic {
        prefix: usize,
        preserves_prefix: bool,
    },
    Implicit {
        local: &'a str,
        global: &'a str,
        advance: bool,
        row: &'static Function,
    },
}

impl Evaluation<'_> {
    pub(crate) fn appends(self) -> bool {
        matches!(
            self,
            Self::Edit(Edit {
                inputs: EditInputs::Variadic {
                    preserves_prefix: true,
                    ..
                },
                ..
            })
        )
    }
    pub(crate) fn consumes(self) -> bool {
        matches!(
            self,
            Self::Edit(Edit {
                inputs: EditInputs::Implicit { .. },
                ..
            })
        )
    }
}
#[derive(Clone, Debug)]
pub(crate) struct Format {
    count: &'static Function,
    advance: &'static Function,
}

#[derive(Clone, Debug)]
pub(crate) struct Field<'a> {
    pub ty: Ty,
    pub width: usize,
    pub format: Format,
    pub modifiers: &'a str,
}
#[derive(Clone, Debug, Default)]
pub(crate) struct Alphabet<'a> {
    pub fields: BTreeMap<char, Field<'a>>,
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
    ContainerKey,
    ContainerValue,
    Result,
    List,
    Integer(usize),
    Minimum(usize),
}
pub(crate) type SiteFunction = projection::Application<SiteInput>;
#[derive(Clone, Copy, Debug)]
pub(crate) enum Destination {
    Result,
    CachedResult,
    List,
    Success,
    Minimum,
}

#[derive(Clone, Debug)]
pub(crate) enum Step<'a> {
    Project(Destination, SiteFunction),
    EffectWhen(SiteFunction, Effects, Option<usize>),
    Transform(&'static Function),
    Bind(&'a str, bool),
    PreserveRecords,
    Scan(Arc<Alphabet<'a>>, usize, usize),
    Context(Projection),
    Singleton,
    TextPath,
    Cache(&'a str, Ty),
    SuccessOnHit,
}

#[derive(Clone, Default)]
pub(crate) struct Partition<'a> {
    pub pattern: usize,
    pub source: usize,
    pub numeric_parts: Vec<&'a str>,
    pub normalized_prefix: Option<(usize, Vec<&'a str>)>,
    pub captured_literal: bool,
}

#[derive(Clone)]
pub(crate) struct Pairs<'a> {
    pub separators: &'a str,
    pub punctuation: &'a str,
    pub default: Ty,
    pub suffixes: BTreeMap<&'a str, Ty>,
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
pub(crate) struct Plan<'a> {
    pub eval: Evaluation<'a>,
    pub fact: Option<Fact>,
    pub inputs: Inputs,
    pub pairs: Option<Pairs<'a>>,
    pub steps: Vec<Step<'a>>,
    pub text: Option<usize>,
    pub test_context: bool,
    pub single_value: bool,
    pub partition: Option<Partition<'a>>,
    pub numeric_literal: Option<(usize, Vec<&'a str>)>,
    pub key_sequence: bool,
    pub key_at: Option<usize>,
    pub declared_when: Option<SiteFunction>,
    pub terminate: bool,
    pub core_only: bool,
    pub weak: bool,
}

#[derive(Clone)]
pub(crate) struct Builtin<'a> {
    pub name: &'a str,
    pub sig: Sig,
    pub min: usize,
    pub max: Option<usize>,
    pub plan: Plan<'a>,
}

type Library<'a> = BTreeMap<String, Builtin<'a>>;
fn declarations() -> Result<Library<'static>, String> {
    let mut library = Library::new();
    for source in kataron_models::STANDARD_LIBRARY {
        load(source, &mut library)?;
    }
    for source in kataron_models::MODULE_INTERFACES {
        let mut entries = Library::new();
        let package = load(source, &mut entries)?;
        for (name, spec) in entries {
            let key = format!("{package}::{name}");
            if library.insert(key.clone(), spec).is_some() {
                return Err(format!("duplicate contract {key}"));
            }
        }
    }
    Ok(library)
}

struct Linked {
    calls: Library<'static>,
    policy: Policy<'static>,
}
static LIB: LazyLock<Result<Linked, String>> = LazyLock::new(|| {
    let mut library = declarations()?;
    let policy = rules::standard(&mut library)?;
    Ok(Linked {
        calls: library,
        policy,
    })
});

pub(crate) fn bundled_error() -> Option<&'static str> {
    LIB.as_ref()
        .err()
        .map(String::as_str)
        .or_else(environment::error)
        .or_else(api::error)
}

/// Compile an edited policy against the bundled capabilities in isolation.
/// Dropping this table is essential: editing source never installs host operations.
pub(crate) fn validate_source(
    package: Option<&str>,
    source: &str,
) -> Result<(), (crate::Span, String)> {
    let mut at = "";
    let result = match package {
        Some("Kataron::Perl::Rules") => rules::validate(source, &mut at),
        Some("Kataron::Provider::Bindings") => api::validate(source, &mut at),
        _ => return Ok(()),
    };
    result.map_err(|error| {
        // The reader borrows each token directly from the input document.
        let offset = if at.is_empty() {
            0
        } else {
            at.as_ptr().addr() - source.as_ptr().addr()
        };
        (offset..offset + at.len(), error)
    })
}

pub(crate) fn lookup(name: &str) -> Option<&'static Builtin<'static>> {
    if name.contains("::") {
        return None;
    }
    LIB.as_ref().ok()?.calls.get(name)
}

pub(crate) fn module(key: &str) -> Option<&'static Builtin<'static>> {
    if !key.contains("::") {
        return None;
    }
    LIB.as_ref().ok()?.calls.get(key)
}

pub(crate) fn candidate(name: &str) -> Option<&'static Builtin<'static>> {
    lookup(name.strip_prefix("CORE::").unwrap_or(name))
}

impl crate::ir::Op<'_> {
    pub(crate) fn evaluation(self) -> Option<Evaluation<'static>> {
        Some(self.candidate_plan()?.eval)
    }
    pub(crate) fn fact(self) -> Option<Fact> {
        self.candidate_plan()?.fact
    }
    fn candidate_plan(self) -> Option<&'static Plan<'static>> {
        let name = match self {
            Self::Builtin(name) => name,
            Self::Call(name) => name.strip_prefix("CORE::")?,
            _ => return None,
        };
        candidate(name).map(|b| &b.plan)
    }
}

// Structural passes run before name resolution. They conservatively
// invalidate facts for potential writes and never establish a result type.
pub(crate) fn array_write(name: &str, growth_only: bool) -> bool {
    let Some(b) = candidate(name) else {
        return false;
    };
    matches!(b.plan.eval, Evaluation::Edit(_)) && !(growth_only && b.plan.eval.consumes())
}

fn load(source: &'static str, lib: &mut Library<'static>) -> Result<&'static str, String> {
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

fn insert<'a>(
    lib: &mut Library<'a>,
    name: &'a str,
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

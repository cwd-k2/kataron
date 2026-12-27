//! Lower the embedded .pt files once, with the same parser and type algebra
//! as project interfaces. No Perl interpreter, filesystem or project scope.
mod rules;
#[cfg(test)]
mod tests;
use crate::{
    Document, signature, source,
    types::{Effects, Names, Sig, Ty},
};
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Evaluation {
    #[default]
    Arguments,
    TextList,
    Probe {
        defined: bool,
    },
    ReferenceKind,
    StackFrame(usize),
    AttachClass,
    EditText,
    DecodeLayout,
    ReverseList,
    Keys,
    Values,
    Pair,
    Delete,
    Insert {
        front: bool,
    },
    Remove {
        front: bool,
    },
    ReplaceRange,
    Open(usize, &'static str),
    Buffer(usize),
    Stat(usize),
    FileTest,
}

#[derive(Clone)]
pub(crate) struct Builtin {
    pub name: &'static str,
    pub sig: Sig,
    pub min: usize,
    pub max: Option<usize>,
    pub eval: Evaluation,
    pub text: Option<usize>,
    pub write: Option<(usize, usize, Effects)>,
    pub local_args: bool,
    pub local_fresh: bool,
    pub defined_at_zero: Option<usize>,
    pub empty_effect: Option<Effects>,
    pub propagate_undef: bool,
    pub terminate: bool,
    pub cache: bool,
    pub handle: bool,
}

type Library = BTreeMap<&'static str, Builtin>;
static LIB: LazyLock<Library> = LazyLock::new(|| {
    let mut library = Library::new();
    for source in kataron_models::STANDARD_LIBRARY {
        load(source, &mut library).expect("invalid embedded Kataron interface");
    }
    rules::lower(kataron_models::STANDARD_RULES, &mut library).expect("invalid standard rules");
    library
});

pub(crate) fn lookup(name: &str) -> Option<&'static Builtin> {
    LIB.get(name)
}

fn load(source: &'static str, lib: &mut Library) -> Result<(), String> {
    let doc = Document::new(source.into());
    let root = doc.root();
    let report = crate::workspace::validate_interface(&doc);
    if !report.issues().is_empty() {
        return Err(format!("{:?}", report.issues()));
    }
    let names = Names::new();
    for item in root.children() {
        match item.kind() {
            "package_statement" => continue,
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
                let max = (!params
                    .last()
                    .is_some_and(|p| p.kind() == "slurpy_parameter"))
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
    Ok(())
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
        eval: Evaluation::Arguments,
        text: None,
        write: None,
        local_args: false,
        local_fresh: false,
        defined_at_zero: None,
        empty_effect: None,
        propagate_undef: false,
        terminate: false,
        cache: true,
        handle: false,
    };
    if lib.insert(name, entry).is_some() {
        return Err(format!("duplicate builtin {name}"));
    }
    Ok(())
}

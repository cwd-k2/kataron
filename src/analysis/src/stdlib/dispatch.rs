//! Import, inheritance and dispatch vocabulary is shared by indexing,
//! interface validation and call resolution. No package is loaded.
use crate::syntax::literal_rules;
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Algorithm {
    Dfs,
    C3,
    Unknown,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Directive {
    NoImports,
    Constants,
    StringOverload(&'static str),
    Parents(&'static str),
    Order,
}

pub(crate) struct Dispatch {
    modules: BTreeMap<&'static str, Directive>,
    algorithms: BTreeMap<&'static str, Algorithm>,
    pub parents: &'static str,
    pub attribute: &'static str,
    pub constructor: &'static str,
    pub next: &'static str,
    prefix: &'static str,
}

pub(crate) static DISPATCH: LazyLock<Dispatch> =
    LazyLock::new(|| link(kataron_models::DISPATCH).expect("invalid dispatch policy"));
impl Dispatch {
    pub(crate) fn directive(&self, module: &str) -> Option<Directive> {
        self.modules.get(module).copied()
    }
    pub(crate) fn no_imports(&self, module: &str) -> bool {
        matches!(
            self.directive(module),
            Some(Directive::NoImports | Directive::Order | Directive::Parents(_))
        )
    }
    pub(crate) fn order(&self, mode: &str) -> Algorithm {
        self.algorithms
            .get(mode)
            .copied()
            .unwrap_or(Algorithm::Unknown)
    }
    pub(crate) fn parent_method<'a>(&self, name: &'a str) -> Option<&'a str> {
        name.strip_prefix(self.prefix)
    }
}

fn link(source: &'static str) -> Result<Dispatch, String> {
    let mut modules = BTreeMap::new();
    let mut algorithms = BTreeMap::new();
    let mut hierarchy = None;
    let mut constructor = None;
    let mut next = None;
    let mut prefix = None;
    let mut add = |name: &'static str, kind| {
        if name.is_empty() || modules.insert(name, kind).is_some() {
            return Err(format!("invalid or duplicate directive {name}"));
        }
        Ok(())
    };
    for clause in literal_rules::collect(source)? {
        let rows = clause.body.iter().map(Vec::as_slice).collect::<Vec<_>>();
        match (clause.head.as_slice(), rows.as_slice()) {
            (["no_imports", names @ ..], []) => {
                for &name in names {
                    add(name, Directive::NoImports)?;
                }
            }
            (["constants", name], []) => add(name, Directive::Constants)?,
            (["string_overload", name, op], []) => add(name, Directive::StringOverload(op))?,
            (["parents", names @ ..], [["ignore", flag]]) => {
                for &name in names {
                    add(name, Directive::Parents(flag))?;
                }
            }
            (["linearization", name], modes) if !modes.is_empty() => {
                add(name, Directive::Order)?;
                for mode in modes {
                    let (key, algorithm) = match *mode {
                        ["depth_first", key] => (*key, Algorithm::Dfs),
                        ["monotonic", key] => (*key, Algorithm::C3),
                        _ => return Err("unknown linearization".into()),
                    };
                    if algorithms.insert(key, algorithm).is_some() {
                        return Err(format!("ambiguous order {key}"));
                    }
                }
            }
            (["hierarchy", key, attr], []) if hierarchy.is_none() && key.starts_with('@') => {
                hierarchy = Some((*key, *attr))
            }
            (["constructor", key], [])
                if constructor.is_none() && crate::source::identifier(key) =>
            {
                constructor = Some(*key)
            }
            (["next_method", key], []) if next.is_none() && !key.is_empty() => next = Some(*key),
            (["super_prefix", key], []) if prefix.is_none() && key.ends_with("::") => {
                prefix = Some(*key)
            }
            _ => return Err(format!("invalid dispatch rule {:?}", clause.head)),
        }
    }
    let (parents, attribute) = hierarchy.ok_or("missing ancestry")?;
    Ok(Dispatch {
        modules,
        algorithms,
        parents,
        attribute,
        constructor: constructor.ok_or("missing constructor")?,
        next: next.ok_or("missing continuation")?,
        prefix: prefix.ok_or("missing super prefix")?,
    })
}

//! Read-only facts for expressions and names supplied by the host.
//! Linking resolves references to checked declarations once.
use super::*;
use crate::syntax::literal_rules::{self, Clause};

#[derive(Default)]
struct Environment {
    iterations: BTreeMap<&'static str, BTreeMap<&'static str, Iteration>>,
    names: BTreeMap<&'static str, Ambient>,
    forms: BTreeMap<&'static str, Arc<Form>>,
}

#[derive(Clone)]
pub(crate) struct Ambient {
    pub read: Ty,
    pub write: Option<Ty>,
    pub constant: bool,
    pub numeric_counter: bool,
}
pub(crate) struct Form {
    pub label: &'static str,
    pub row: Effects,
    pub result: Ty,
    pub binding: Option<&'static str>,
    pub zero: Option<&'static str>,
}

pub(crate) enum Iteration {
    Topic { outputs: bool, scalar: Ty },
    Permutation(Vec<&'static str>),
}

pub(crate) fn iteration(n: crate::syntax::Expr<'_>) -> Option<&'static Iteration> {
    let operators = ENVIRONMENT.as_ref().ok()?.iterations.get(n.kind())?;
    let text = n.text();
    let op = text
        .strip_prefix("CORE::")
        .unwrap_or(text)
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .next()?;
    operators.get(op)
}

static ENVIRONMENT: LazyLock<Result<Environment, String>> =
    LazyLock::new(|| link(kataron_models::ENVIRONMENT));

pub(super) fn error() -> Option<&'static str> {
    ENVIRONMENT.as_ref().err().map(String::as_str)
}

pub(crate) fn name(key: &str) -> Option<&'static Ambient> {
    ENVIRONMENT.as_ref().ok()?.names.get(key)
}
pub(crate) fn form(kind: &str) -> Option<&'static Form> {
    ENVIRONMENT.as_ref().ok()?.forms.get(kind).map(Arc::as_ref)
}

fn link(source: &'static str) -> Result<Environment, String> {
    let mut env = Environment::default();
    let value = |s: &str| signature::value(s, &Names::new());
    let mut declare = |name: &'static str, spec: Ambient| {
        if env.names.insert(name, spec).is_some() {
            return Err(format!("duplicate ambient name {name}"));
        }
        Ok(())
    };
    for Clause { head, body, .. } in literal_rules::collect(source)? {
        match head.as_slice() {
            ["ambient", ty, mode @ ("constant" | "variable"), names @ ..]
                if body.is_empty() && !names.is_empty() =>
            {
                let (sigil, read) = match value(ty)? {
                    Ty::Storage(t) if matches!(*t, Ty::Array(_)) => ('@', *t),
                    Ty::Storage(_) => return Err("expected array storage or scalar".into()),
                    ty => ('$', ty),
                };
                for &key in names {
                    if !key.starts_with(sigil) || key.len() < 2 {
                        return Err(format!("invalid ambient name or shape {key}"));
                    }
                    declare(
                        key,
                        Ambient {
                            read: read.clone(),
                            write: None,
                            constant: *mode == "constant",
                            numeric_counter: false,
                        },
                    )?;
                }
            }
            ["map", key, read, write] if key.strip_prefix('%').is_some_and(source::identifier) => {
                let mut spec = Ambient {
                    read: Ty::Hash(Box::new(value(read)?)),
                    write: Some(Ty::Hash(Box::new(value(write)?))),
                    constant: false,
                    numeric_counter: false,
                };
                for rule in &body {
                    match rule.as_slice() {
                        ["constant_key"] if !spec.constant => spec.constant = true,
                        ["numeric_counter"] if !spec.numeric_counter => spec.numeric_counter = true,
                        _ => return Err(format!("invalid map property {rule:?}")),
                    }
                }
                declare(key, spec)?;
            }
            ["iteration", kind, name, args @ ..] if body.is_empty() => {
                let op = match args {
                    [mode @ ("outputs" | "selected"), ty] => Iteration::Topic {
                        outputs: *mode == "outputs",
                        scalar: value(ty)?,
                    },
                    ["permutation", keys @ ..]
                        if !keys.is_empty() && keys.iter().all(|k| k.starts_with('$')) =>
                    {
                        Iteration::Permutation(keys.to_vec())
                    }
                    _ => return Err(format!("invalid iteration {name}")),
                };
                if env
                    .iterations
                    .entry(kind)
                    .or_default()
                    .insert(name, op)
                    .is_some()
                {
                    return Err(format!("duplicate iteration {name}"));
                }
            }
            ["expression", kinds @ ..] if !kinds.is_empty() => {
                let (first, rest) = body.split_first().ok_or("missing expression contract")?;
                let (label, row, result) = match first.as_slice() {
                    ["contract", id] => {
                        let b = lookup(id)
                            .filter(|b| {
                                b.min == 0
                                    && b.plan.declared_when.is_none()
                                    && b.plan.steps.is_empty()
                                    && !b.plan.terminate
                            })
                            .ok_or("expected unconditional zero-argument contract")?;
                        (
                            b.name,
                            b.sig.effects.clone().ok_or("missing effects")?,
                            b.sig.ret.clone(),
                        )
                    }
                    ["result", label, row, ty] => (
                        *label,
                        signature::contract::effect(row, &Names::new(), &[])?,
                        signature::contract::interface_result(ty)?,
                    ),
                    _ => return Err(format!("invalid expression contract {first:?}")),
                };
                let mut spec = Form {
                    label,
                    row,
                    result,
                    binding: None,
                    zero: None,
                };
                for prop in rest {
                    match prop.as_slice() {
                        ["loop_binding", key] if key.starts_with('$') && spec.binding.is_none() => {
                            spec.binding = Some(key)
                        }
                        ["defined_when_zero", key]
                            if key.starts_with('$') && spec.zero.is_none() =>
                        {
                            spec.zero = Some(key)
                        }
                        _ => return Err(format!("invalid expression property {prop:?}")),
                    }
                }
                let spec = Arc::new(spec);
                for &kind in kinds {
                    if !source::identifier(kind) || env.forms.insert(kind, spec.clone()).is_some() {
                        return Err(format!("invalid or duplicate form {kind}"));
                    }
                }
            }
            _ => return Err(format!("invalid environment rule {head:?}")),
        }
    }
    for form in env.forms.values() {
        if let Some(key) = form.zero
            && !env.names.get(key).is_some_and(|spec| spec.read == Ty::Int)
        {
            return Err(format!("expected integer status {key}"));
        }
    }
    Ok(env)
}

#[cfg(test)]
#[test]
fn environment_requires_declared_evidence() {
    link(kataron_models::ENVIRONMENT).unwrap();
    for invalid in [
        "package Local; def x: Rule = rule(['ambient', 'Int', 'variable', '@x']);",
        "package Local; def x: Rule = rule(['expression', 'expr'], ['contract', 'absent']);",
        "package Local; def x: Rule = rule(['expression', 'expr'], ['result', 'test', 'IO', 'Str'], ['defined_when_zero', '$status']);",
        "package Local; def x: Rule = rule(['map', '%x', 'Str', 'Str'], ['constant_key'], ['constant_key']);",
    ] {
        assert!(link(invalid).is_err(), "{invalid}");
    }
}

//! Only embedded literal heads and premises are accepted. Reading a project
//! can never execute Perl or extend the standard library's trusted operations.
use super::*;
use crate::prelude::CLAUSES;
use crate::syntax::literal_rules::{Clause, Words};

mod edit;
mod inputs;
mod plan;

#[cfg(test)]
pub(super) fn lower(source: &'static str, lib: &mut Library) -> Result<(), String> {
    link(&crate::syntax::literal_rules::collect(source)?, lib)
}

pub(super) fn standard(lib: &mut Library) -> Result<(), String> {
    link(&CLAUSES, lib)
}

fn link(clauses: &[Clause], lib: &mut Library) -> Result<(), String> {
    use crate::types::reduction::Kind::Int;
    let mut formats = BTreeMap::new();
    for Clause { head, body } in clauses {
        if let (["format", id, count, threshold, advance], []) = (head.as_slice(), body.as_slice())
        {
            let format = Format {
                count: projection::operator(count, &[Int], Int)?,
                threshold: projection::operator(threshold, &[Int], Int)?,
                advance: projection::operator(advance, &[Int, Int, Int], Int)?,
            };
            if formats.insert(*id, format).is_some() {
                return Err(format!("duplicate format {id}"));
            }
        }
    }
    let mut tables = BTreeMap::<&str, Alphabet>::new();
    let mut rules = BTreeMap::new();
    for Clause { head, body } in clauses {
        match (head.as_slice(), body.as_slice()) {
            (["nominal", _, ..] | ["format", _, _, _, _], []) => {}
            (["declare", row, ty, targets @ ..], []) if !targets.is_empty() => {
                let sig = Sig {
                    implicit_args: false,
                    requires: vec![],
                    vars: vec![],
                    args: vec![Ty::Any],
                    ret: signature::value(ty, &Names::new())?,
                    effects: Some(effect(row)?),
                };
                for name in targets {
                    insert(lib, name, sig.clone(), 0, Some(1))?;
                }
            }
            (["layout", table, repeat, group], []) => {
                let chars: Vec<_> = repeat.chars().chain(group.chars()).collect();
                let [rest, left, right] = chars[..] else {
                    return Err("invalid layout delimiters".into());
                };
                if repeat.chars().count() != 1
                    || left == right
                    || chars.iter().any(|c| !c.is_ascii_punctuation())
                    || tables
                        .entry(*table)
                        .or_default()
                        .grammar
                        .replace((rest, left, right))
                        .is_some()
                {
                    return Err(format!("invalid or duplicate grammar {table}"));
                }
            }
            (["field", table, codes, ty, mode, width, flags @ ..], []) => {
                let width = positive(width)?;
                let format = formats
                    .get(mode)
                    .ok_or_else(|| format!("unknown format {mode}"))?;
                if codes.is_empty() {
                    return Err("missing field code".into());
                }
                let modifiers = match flags {
                    [] => "",
                    [marks] if marks.chars().all(|c| c.is_ascii_punctuation()) => *marks,
                    _ => return Err("invalid field modifier".into()),
                };
                let alphabet = tables.entry(*table).or_default();
                let ty = signature::value(ty, &Names::new())?;
                for code in codes.chars() {
                    if !code.is_ascii_alphabetic()
                        || alphabet
                            .fields
                            .insert(
                                code,
                                Field {
                                    ty: ty.clone(),
                                    format: format.clone(),
                                    width,
                                    modifiers,
                                },
                            )
                            .is_some()
                    {
                        return Err(format!("invalid or duplicate code {table}.{code}"));
                    }
                }
            }
            ([kind @ ("builtin" | "library"), targets @ ..], _)
                if !targets.is_empty() && !body.is_empty() =>
            {
                for &name in targets {
                    if name.contains("::") != (*kind == "library") {
                        return Err(format!("invalid {kind} name {name}"));
                    }
                    if rules.insert(name, body.as_slice()).is_some() {
                        return Err(format!("multiple plans for {name}"));
                    }
                }
            }
            _ => return Err(format!("invalid rule {head:?}")),
        }
    }
    for alphabet in tables.values() {
        if alphabet.fields.is_empty()
            || alphabet.grammar.is_some_and(|(rest, left, right)| {
                rest == left
                    || rest == right
                    || alphabet.fields.values().any(|f| f.modifiers.contains(rest))
            })
        {
            return Err("empty or ambiguous layout".into());
        }
    }
    let tables = tables
        .into_iter()
        .map(|(name, t)| (name, Arc::new(t)))
        .collect();
    for (name, program) in rules {
        let spec = lib
            .get_mut(name)
            .ok_or_else(|| format!("unknown builtin {name}"))?;
        plan::compile(spec, program, &tables).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(())
}

fn effect(name: &str) -> Result<Effects, String> {
    signature::contract::effect(name, &Names::new(), &[])
}
fn positive(text: &str) -> Result<usize, String> {
    text.parse::<usize>()
        .ok()
        .filter(|i| (1..=256).contains(i))
        .ok_or_else(|| format!("invalid operand {text}"))
}

//! Only embedded literal heads and premises are accepted. Reading a project
//! can never execute Perl or extend the standard library's trusted operations.
use super::*;
use crate::prelude::{CLAUSES, NOMINALS};
use crate::syntax::literal_rules::{Clause, Words};

mod plan;

#[cfg(test)]
pub(super) fn lower(source: &'static str, lib: &mut Library) -> Result<(), String> {
    link(&crate::syntax::literal_rules::collect(source)?, lib)
}

pub(super) fn standard(lib: &mut Library) -> Result<(), String> {
    link(&CLAUSES, lib)
}

fn link(clauses: &[Clause], lib: &mut Library) -> Result<(), String> {
    let mut tables = BTreeMap::<&str, Alphabet>::new();
    let mut rules = BTreeMap::new();
    for Clause { head, body } in clauses {
        match (head.as_slice(), body.as_slice()) {
            (["nominal", _, ..], []) => {}
            (["declare", row, ty, targets @ ..], []) if !targets.is_empty() => {
                let sig = Sig {
                    implicit_args: false,
                    requires: vec![],
                    vars: vec![],
                    args: vec![Ty::Any],
                    ret: signature::value(ty, &Names::new())?.nullable(),
                    effects: Some(effect(row)?),
                };
                for name in targets {
                    insert(lib, name, sig.clone(), 0, Some(1))?;
                }
            }
            (["field", table, codes, ty, mode, width, flags @ ..], []) => {
                let width = positive(width)?;
                let unit = match *mode {
                    "repeat" => Unit::Repeat(width),
                    "take" => Unit::Take(width),
                    _ => return Err(format!("invalid unit {mode}")),
                };
                let endian = match flags {
                    [] => false,
                    ["endian"] => true,
                    _ => return Err("invalid field modifier".into()),
                };
                let alphabet = tables.entry(*table).or_default();
                let ty = signature::value(ty, &Names::new())?;
                for code in codes.chars() {
                    if !code.is_ascii_alphabetic()
                        || alphabet
                            .insert(
                                code,
                                Field {
                                    ty: ty.clone(),
                                    unit,
                                    endian,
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

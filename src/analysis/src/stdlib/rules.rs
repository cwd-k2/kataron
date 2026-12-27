//! Only embedded literal heads and premises are accepted. Reading a project
//! can never execute Perl or extend the standard library's trusted operations.
use super::*;
use crate::syntax::Expr;
use std::collections::BTreeSet;
mod plan;

type Words = Vec<&'static str>;

fn term(source: &'static str, node: Expr<'_>) -> Result<Words, String> {
    let list = node
        .first()
        .filter(|v| {
            v.kind() == "quoted_word_list"
                && node.kind() == "anonymous_array_expression"
                && node.children().len() == 1
        })
        .ok_or("expected [qw(...)]")?;
    let content = list.first().ok_or("empty term")?;
    let text = &source[content.span()];
    if text.contains('\\') {
        return Err("escaped rule terms are not supported".into());
    }
    Ok(text.split_whitespace().collect())
}

pub(super) fn lower(source: &'static str, lib: &mut Library) -> Result<(), String> {
    let doc = Document::new(source.into());
    let mut errors = vec![];
    doc.root().report_errors(|_, e| errors.push(e.to_owned()));
    if !errors.is_empty() {
        return Err(errors.join(", "));
    }
    let mut seen = BTreeSet::new();
    let mut tables = BTreeMap::<&str, Alphabet>::new();
    let mut rules = BTreeMap::new();
    // Collect before linking, so declarations and rules can appear in any order.
    for stmt in doc.root().children() {
        match stmt.kind() {
            "package_statement" | "use_version_statement" | "use_statement" => continue,
            "expression_statement" if stmt.text() == "1" => continue,
            "phaser_statement" if stmt.text().starts_with("BEGIN") => {}
            _ => return Err(format!("unexpected rule statement {}", stmt.text())),
        }
        for item in stmt.child("block").ok_or("missing BEGIN block")?.children() {
            let call = item
                .first()
                .filter(|v| v.kind() == "function_call_expression")
                .ok_or("expected literal rule")?;
            let args = call.field("arguments").ok_or("missing rule")?.list();
            let [id, head, body @ ..] = args.as_slice() else {
                return Err("missing head".into());
            };
            if id.kind() != "string_literal" || !seen.insert(id.text()) {
                return Err(format!("invalid or duplicate rule {}", id.text()));
            }
            let head = term(source, *head)?;
            match (call.get("function"), head.as_slice(), body) {
                ("add_fact", ["declare", row, ty, targets @ ..], []) if !targets.is_empty() => {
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
                ("add_fact", ["field", table, codes, ty, mode, width, flags @ ..], []) => {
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
                ("add_rule", ["builtin", targets @ ..], _)
                    if !targets.is_empty() && !body.is_empty() =>
                {
                    let program = body
                        .iter()
                        .map(|&v| term(source, v))
                        .collect::<Result<Vec<_>, _>>()?;
                    for &name in targets {
                        if rules.insert(name, program.clone()).is_some() {
                            return Err(format!("multiple plans for {name}"));
                        }
                    }
                }
                _ => return Err(format!("invalid rule {}", id.text())),
            }
        }
    }
    for (name, program) in rules {
        let spec = lib
            .get_mut(name)
            .ok_or_else(|| format!("unknown builtin {name}"))?;
        plan::compile(spec, &program, &tables).map_err(|e| format!("{name}: {e}"))?;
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

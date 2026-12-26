//! Ground source facts for declaration providers. No symbol is resolved by
//! loading a Perl module or calling its import routine.
use super::{Row, Term, Term::*};
use crate::{
    extension::{import_arguments, literal},
    source::{identifier, qualify},
    syntax::Expr,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Imports<'a> {
    modules: BTreeSet<&'a str>,
    names: BTreeMap<&'a str, Option<&'a str>>,
}

impl<'a> Imports<'a> {
    pub(super) fn observe(&mut self, statement: Expr<'a>) {
        let module = statement.get("module");
        self.modules.insert(module);
        let Some(request) = import_arguments(statement) else {
            return;
        };
        if request.replaceable.is_none() {
            return;
        }
        for (name, _) in request.names {
            if identifier(name) {
                self.names
                    .entry(name)
                    .and_modify(|owner| {
                        if *owner != Some(module) {
                            *owner = None;
                        }
                    })
                    .or_insert(Some(module));
            }
        }
    }

    pub(super) fn facts(&self, pkg: &str, locals: &BTreeSet<String>) -> Vec<Row> {
        let mut facts = vec![];
        for module in &self.modules {
            facts.push(vec!["use".into(), (*module).into()]);
        }
        for (name, owner) in &self.names {
            if let Some(module) = owner
                && !locals.contains(&qualify(pkg, name))
            {
                facts.push(vec!["imported".into(), (*module).into(), (*name).into()]);
            }
        }
        facts
    }
}
fn value(n: Expr<'_>, depth: u8) -> Term {
    if let Some(s) = literal(n) {
        return List(vec!["str".into(), s.into()]);
    }
    if n.kind() == "number" {
        return List(vec!["number".into(), n.text().into()]);
    }
    if n.kind() == "bareword" {
        return List(vec!["bareword".into(), n.text().into()]);
    }
    if depth < 8 && n.kind() == "anonymous_array_expression" {
        let mut items = vec!["array_literal".into()];
        for child in n.children().into_iter().flat_map(Expr::list) {
            items.push(value(child, depth + 1))
        }
        return List(items);
    }
    if depth < 8 && !n.get("function").is_empty() {
        let mut parts = vec!["apply".into(), n.get("function").into()];
        if let Some(args) = n.field("arguments") {
            parts.extend(args.list().into_iter().map(|a| value(a, depth + 1)))
        }
        return List(parts);
    }
    List(vec!["opaque".into(), n.kind().into()])
}

// A prototype-less parse may group the following options with a bare call.
// Only a provider-declared unary import can restore that comma boundary.
// Parenthesized calls are already delimited by Perl and are never split.
fn pairs(tail: &[Expr<'_>], unary: &BTreeSet<String>) -> Option<Vec<Term>> {
    let mut pending = tail.iter().flat_map(|n| n.list()).collect::<Vec<_>>();
    pending.reverse();
    let mut map = BTreeMap::new();
    while let Some(key) = pending.pop() {
        let key = literal(key)?;
        let n = pending.pop()?;
        let name = n.get("function");
        let option = if n.kind() == "ambiguous_function_call_expression" && unary.contains(name) {
            let args = n.field("arguments")?;
            let mut values = args.list().into_iter();
            let first = values.next()?;
            pending.extend(values.rev());
            List(vec!["apply".into(), name.into(), value(first, 1)])
        } else {
            value(n, 0)
        };
        if map.insert(key, option).is_some() {
            return None;
        }
    }
    Some(
        map.into_iter()
            .map(|(k, v)| List(vec![k.into(), v]))
            .collect(),
    )
}

pub(super) fn declaration(
    rules: &super::Rules,
    pkg: &str,
    mut facts: Vec<Row>,
    name: &str,
    args: &[Expr<'_>],
) -> Vec<Row> {
    let unary = facts
        .iter()
        .filter_map(|row| match row.as_slice() {
            [Atom(kind), Atom(module), Atom(symbol)]
                if kind == "imported" && rules.unary_imports.contains(&qualify(module, symbol)) =>
            {
                Some(symbol.clone())
            }
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    facts.push(vec!["declaration".into(), pkg.into(), name.into()]);
    for (i, n) in args.iter().enumerate() {
        facts.push(vec!["arg".into(), Atom(i.to_string()), value(*n, 0)])
    }
    for &start in &rules.offsets {
        if let Some(options) = args.get(start..).and_then(|tail| pairs(tail, &unary)) {
            facts.push(vec!["pairs".into(), Atom(start.to_string()), List(options)])
        }
    }
    facts
}

//! Link expression constraints and effects. Observations are read-only.
use super::{projection::Application, *};
use crate::types::{
    Judgment, Verdict,
    reduction::{Kind, Value},
};
use std::collections::BTreeSet;

mod operator;
use operator::Constraint;
pub(crate) use operator::{Evidence, Operator};

#[derive(Clone, Copy, Ord, PartialOrd, Eq, PartialEq)]
pub(crate) enum Event {
    Write,
    Require,
    Raise,
}

#[derive(Default)]
pub(super) struct Policy<'a> {
    constraints: BTreeMap<&'a str, Arc<Constraint<'a>>>,
    binary: BTreeMap<&'a str, Arc<Operator<'a>>>,
    unary: BTreeMap<&'a str, Arc<Operator<'a>>>,
    events: BTreeMap<Event, Effects>,
    ambient: BTreeSet<&'a str>,
}
impl<'a> Policy<'a> {
    pub(super) fn add(&mut self, head: &[&'a str], body: &[Vec<&'a str>]) -> Result<(), String> {
        match (head, body) {
            (["event", name, labels @ ..], []) if !labels.is_empty() => {
                let event = match *name {
                    "write" => Event::Write,
                    "raise" => Event::Raise,
                    "require" => Event::Require,
                    _ => return Err(format!("invalid event {name}")),
                };
                let mut row = Effects::default();
                for &label in labels {
                    if !source::identifier(label) || !row.labels.insert(label.into()) {
                        return Err(format!("invalid or duplicate label {label}"));
                    }
                }
                if self.events.insert(event, row).is_some() {
                    return Err(format!("duplicate event {name}"));
                }
            }
            (["ambient_effects", labels @ ..], []) if !labels.is_empty() => {
                for &label in labels {
                    if !source::identifier(label) || !self.ambient.insert(label) {
                        return Err(format!("invalid or duplicate effect {label}"));
                    }
                }
            }
            (["binary", key, ops @ ..], _) if !ops.is_empty() => {
                let constraint = if *key == "any" {
                    None
                } else {
                    Some(
                        self.constraints
                            .get(key)
                            .ok_or_else(|| format!("unknown constraint {key}"))?
                            .clone(),
                    )
                };
                Operator::register(&mut self.binary, ops, body, 2, constraint)?;
            }
            (["unary", ops @ ..], _) if !ops.is_empty() => {
                Operator::register(&mut self.unary, ops, body, 1, None)?
            }
            _ => return Err(format!("invalid policy {head:?}")),
        }
        Ok(())
    }
    pub(super) fn complete(&self) -> Result<(), String> {
        for event in [Event::Write, Event::Require, Event::Raise] {
            if !self.events.contains_key(&event) {
                return Err("missing event effect".into());
            }
        }
        Ok(())
    }
}
fn policy() -> Option<&'static Policy<'static>> {
    Some(&LIB.as_ref().ok()?.policy)
}
pub(crate) fn ambient(label: &str) -> bool {
    policy().is_some_and(|p| p.ambient.contains(label))
}
impl Event {
    pub(crate) fn effects(self) -> Effects {
        policy()
            .and_then(|p| p.events.get(&self))
            .cloned()
            .unwrap_or_else(|| Effects::variable("!invalid_policy".into()))
    }
}
pub(crate) fn unary(op: &str) -> Option<&'static Operator<'static>> {
    policy()?.unary.get(op).map(Arc::as_ref)
}
pub(crate) fn operator(op: &str) -> Option<&'static Operator<'static>> {
    policy()?.binary.get(op).map(Arc::as_ref)
}
pub(crate) fn binary(op: &str, a: Ty, b: Ty, given: &[Judgment]) -> Ty {
    operator(op).map_or(Ty::Unknown, |rule| rule.result(&[a, b], given))
}

#[cfg(test)]
#[test]
fn operator_semantics_follow_the_linked_clause_not_the_spelling() {
    use Ty::*;
    let source = kataron_models::STANDARD_RULES;
    for bad in [
        source.replace("'coercion', '+'", "'missing', '+'"),
        source.replace("'probe_slot'", "'literal_case'"),
        source.replace("'parameter:1'", "'parameter:2'"),
        source.replace("'all:Int|Num|Bool'", "'all:Int|NotAType'"),
        source.replace("'numeric_text'", "'invented_fact'"),
    ] {
        assert!(rules::validate(&bad, &mut "").is_err());
    }
    let renamed = source
        .replace("'coercion', '+'", "'coercion', 'custom'")
        .replace("'unary', '-'", "'unary', 'signed'");
    let clauses = crate::syntax::literal_rules::collect(&renamed).unwrap();
    let mut calls = declarations().unwrap();
    let policy = rules::link(&clauses, &mut calls, &mut "").unwrap();
    let rule = &policy.binary["custom"];
    assert_eq!(rule.result(&[Int, Int], &[]), Int);
    let constraint = rule.constraint.as_ref().unwrap();
    let zero = |key| matches!(key, Evidence::LeftZero);
    assert!(constraint.decide([&Int, &Str], 1, zero).unwrap());
    assert!(!constraint.decide([&Int, &Str], 1, |_| false).unwrap());
    assert!(!constraint.decide([&Int, &Unknown], 1, zero).unwrap());
    assert!(constraint.decide([&Int, &Unknown], 1, |_| false).unwrap());
    let eq = policy.binary["=="].constraint.as_ref().unwrap();
    assert!(!eq.decide([&Unknown, &Unknown], 0, |_| false).unwrap());
    assert!(eq.decide([&Unknown, &Int], 0, |_| false).unwrap());
    let unary = &policy.unary["signed"];
    assert_eq!(unary.result(&[Var("T".into())], &[]), Unknown);
    assert_eq!(unary.result(&[Int.nullable()], &[]), Int.nullable());
}

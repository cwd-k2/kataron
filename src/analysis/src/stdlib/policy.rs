//! Link expression constraints and effects. Observations are read-only.
use super::{projection::Application, *};
use crate::types::{
    Judgment, Representation, Verdict,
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
    reference_tags: BTreeMap<&'a str, Representation>,
    decimal: Option<&'static Function>,
    integer: BTreeMap<&'a str, &'static Arc<Function>>,
    constraints: BTreeMap<&'a str, Arc<Constraint<'a>>>,
    binary: BTreeMap<&'a str, Arc<Operator<'a>>>,
    unary: BTreeMap<&'a str, Arc<Operator<'a>>>,
    events: BTreeMap<Event, Effects>,
    ambient: BTreeSet<&'a str>,
}
impl<'a> Policy<'a> {
    pub(super) fn add(&mut self, head: &[&'a str], body: &[Vec<&'a str>]) -> Result<(), String> {
        match (head, body) {
            (["reference_tag", tag, shape], []) if source::identifier(tag) => {
                let kind = match *shape {
                    "array" => Representation::Array,
                    "hash" => Representation::Hash,
                    "scalar" => Representation::Scalar,
                    "code" => Representation::Code,
                    _ => return Err(format!("unknown reference shape {shape}")),
                };
                if self.reference_tags.values().any(|&k| k == kind)
                    || self.reference_tags.insert(tag, kind).is_some()
                {
                    return Err(format!("duplicate reference tag or shape {tag}"));
                }
            }
            (["decimal", name], []) if self.decimal.is_none() => {
                self.decimal = Some(projection::operator(
                    name,
                    &[Kind::Int, Kind::Int, Kind::Int],
                    Kind::Type,
                )?);
            }
            (["integer_infix", op, name], [])
                if op.len() == 1 && op.as_bytes()[0].is_ascii_punctuation() =>
            {
                let f = projection::shared_operator(name, &[Kind::Int, Kind::Int], Kind::Int)?;
                if self.integer.insert(op, f).is_some() {
                    return Err(format!("duplicate literal operator {op}"));
                }
            }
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
        if self.decimal.is_none() {
            return Err("missing decimal projection".into());
        }
        for key in self.integer.keys() {
            if !self.binary.contains_key(key) {
                return Err(format!("undeclared literal operator {key}"));
            }
        }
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
pub(crate) fn reference_tag(tag: &str) -> Option<Representation> {
    policy()?.reference_tags.get(tag).copied()
}
pub(crate) fn decimal(digits: usize, trailing: usize, scale: i64) -> Ty {
    let inputs = [digits as i64, trailing as i64, scale].map(|n| Value::Int(n.try_into().ok()));
    policy()
        .and_then(|p| p.decimal)
        .and_then(|f| f.run(inputs.into()).and_then(Value::ty).ok())
        .unwrap_or(Ty::Num)
}

// Only binary integer operations explicitly linked for literal predicates
// are eligible. A type rule alone never authorizes a value computation.
pub(crate) fn integer_infix(op: &str) -> Option<&'static Arc<Function>> {
    policy()?.integer.get(op).copied()
}

pub(crate) fn needs_ordinary_arithmetic(predicate: &str) -> bool {
    policy().is_none_or(|p| p.integer.keys().any(|op| predicate.contains(*op)))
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
        source.replace("'ARRAY', 'array'", "'ARRAY', 'other'"),
        source.replace("'ARRAY', 'array'", "'HASH', 'array'"),
        source.replace("Scalar::decimal_result", "Scalar::modulo"),
        source.replace("Scalar::modulo", "Scalar::decimal_result"),
        source.replace("'integer_infix', '%'", "'integer_infix', '?'"),
        source.replace("'probe_slot'", "'literal_case'"),
        source.replace("'parameter:1'", "'parameter:2'"),
        source.replace("'all:Int|Num|Bool'", "'all:Int|NotAType'"),
        source.replace("'numeric_text'", "'invented_fact'"),
    ] {
        assert!(rules::validate(&bad, &mut "").is_err());
    }
    let renamed = source
        .replace("'coercion', '+'", "'coercion', 'custom'")
        .replace("'unary', '-'", "'unary', 'signed'")
        .replace("'ARRAY', 'array'", "'Vector', 'array'");
    let clauses = crate::syntax::literal_rules::collect(&renamed).unwrap();
    let mut calls = declarations().unwrap();
    let policy = rules::link(&clauses, &mut calls, &mut "").unwrap();
    assert_eq!(policy.reference_tags["Vector"], Representation::Array);
    assert!(!policy.reference_tags.contains_key("ARRAY"));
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

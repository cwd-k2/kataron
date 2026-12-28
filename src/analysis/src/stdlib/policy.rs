//! Link expression constraints and effects. Observations are read-only.
use super::{projection::Application, *};
use crate::types::{
    Judgment, Verdict,
    reduction::{Kind, Value},
};
use std::collections::BTreeSet;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Domain {
    #[default]
    Any,
    Numeric,
    Coercion,
    Identity,
    Order,
    TextEquality,
    IntegersOnly,
}
#[derive(Clone, Copy)]
enum Operand {
    Type,
    Integral,
    DefinedInt,
    Undef,
    Stable,
}
enum Output {
    Fixed(Ty),
    Apply(Application<(Operand, usize)>),
}
#[derive(Clone, Copy, Ord, PartialOrd, Eq, PartialEq)]
pub(crate) enum Event {
    Write,
    Require,
    Raise,
}

#[derive(Default)]
pub(super) struct Policy<'a> {
    binary: BTreeMap<&'a str, (Domain, Arc<Output>)>,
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
            (["binary", domain, ops @ ..], [result]) if !ops.is_empty() => {
                let domain = match *domain {
                    "any" => Domain::Any,
                    "numeric" => Domain::Numeric,
                    "coercion" => Domain::Coercion,
                    "identity" => Domain::Identity,
                    "order" => Domain::Order,
                    "text_equality" => Domain::TextEquality,
                    "integers_only" => Domain::IntegersOnly,
                    _ => return Err(format!("invalid operand domain {domain}")),
                };
                let output = Arc::new(match result.as_slice() {
                    ["fixed", ty] => Output::Fixed(signature::value(ty, &Names::new())?),
                    ["apply", name, args @ ..] => {
                        Output::Apply(Application::bind(name, args, Kind::Type, |arg| {
                            let (key, i) = arg.split_once(':').ok_or("missing operand")?;
                            let index = match i {
                                "1" => 0,
                                "2" => 1,
                                _ => return Err(format!("invalid operand {arg}")),
                            };
                            let obs = match key {
                                "type" => Operand::Type,
                                "integral" => Operand::Integral,
                                "defined_int" => Operand::DefinedInt,
                                "undef" => Operand::Undef,
                                "stable" => Operand::Stable,
                                _ => return Err(format!("invalid input {key}")),
                            };
                            Ok((
                                if matches!(obs, Operand::Type) {
                                    Kind::Type
                                } else {
                                    Kind::Bool
                                },
                                (obs, index),
                            ))
                        })?)
                    }
                    _ => return Err(format!("invalid binary result {result:?}")),
                });
                for &op in ops {
                    if op.is_empty() || self.binary.insert(op, (domain, output.clone())).is_some() {
                        return Err(format!("invalid or duplicate operator {op}"));
                    }
                }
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
pub(crate) fn domain(op: &str) -> Domain {
    policy()
        .and_then(|p| p.binary.get(op))
        .map(|x| x.0)
        .unwrap_or_default()
}
pub(crate) fn binary(op: &str, a: Ty, b: Ty, given: &[Judgment]) -> Ty {
    let Some((domain, output)) = policy().and_then(|p| p.binary.get(op)) else {
        return Ty::Unknown;
    };
    if *domain == Domain::IntegersOnly && (a != Ty::Int || b != Ty::Int) {
        return Ty::Unknown;
    }
    let inputs = [a, b];
    let integral = |t: &Ty| crate::subtype::check(t, &Ty::Int, given, None) == Verdict::Ok;
    match output.as_ref() {
        Output::Fixed(t) => t.clone(),
        Output::Apply(call) => call
            .run(|(obs, i), _| {
                let t = &inputs[i];
                Ok(Some(match obs {
                    Operand::Type => Value::Type(t.clone()),
                    Operand::Integral => Value::Bool(integral(t)),
                    Operand::DefinedInt => Value::Bool(integral(&t.defined())),
                    Operand::Undef => Value::Bool(*t == Ty::Undef),
                    Operand::Stable => Value::Bool(t.defined() == *t),
                }))
            })
            .ok()
            .flatten()
            .and_then(|v| v.ty().ok())
            .unwrap_or(Ty::Unknown),
    }
}

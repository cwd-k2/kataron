//! Validate operand positions and intermediate shapes before publishing a plan.
//! The sequence state enforces ordered reads and one publication.
use super::inputs::{argument, input};
use super::*;
use crate::types::reduction::Kind;
use Evaluation as E;
use Step::*;
use std::collections::BTreeSet;
fn transform(name: &str) -> Result<&'static Function, String> {
    projection::operator(name, &[Kind::Seq], Kind::Seq)
}

#[derive(PartialEq, Eq)]
enum Shape {
    Value,
    Sequence,
    Context,
}

pub(super) fn compile<'a>(
    spec: &mut Builtin<'a>,
    program: &[Words<'a>],
    tables: &BTreeMap<&str, Arc<Alphabet<'a>>>,
    at: &mut &'a str,
) -> Result<(), String> {
    if let Some(word) = program[0].first() {
        *at = word;
    }
    let evaluation = input(&program[0], spec)?;
    let p = &mut spec.plan;
    let pos = |s: &str| {
        positive(s).and_then(|n| {
            if n <= spec.sig.args.len() {
                Ok(n - 1)
            } else {
                Err(format!("invalid parameter {n}"))
            }
        })
    };
    let mut body = program;
    if let Some(eval) = evaluation {
        p.eval = eval;
        body = &body[1..];
    }
    let mut shape = match p.eval {
        E::Edit(_) if matches!(spec.sig.ret, Ty::Context(..)) => Shape::Sequence,
        E::List => Shape::Sequence,
        _ => Shape::Value,
    };
    let fields = match &spec.sig.ret {
        Ty::Context(_, list) => match &**list {
            Ty::Tuple(ts) => Some(ts.len()),
            _ => None,
        },
        _ => None,
    };
    let eval = p.eval;
    let application = |op: &str, args: &[&str], output, guard: bool| {
        use SiteInput as I;
        SiteFunction::bind(op, args, output, |s| {
            let (key, index) = s.split_once(':').map_or((s, None), |(k, i)| (k, Some(i)));
            Ok(match (key, index) {
                ("arity", None) => (Kind::Int, I::Arity),
                ("inside", None) => (Kind::Bool, I::Inside),
                ("local_frame", None) => (Kind::Bool, I::LocalFrame),
                ("fresh", Some(i)) => (Kind::Bool, I::Fresh(pos(i)?)),
                ("arguments", Some(i)) => (Kind::Bool, I::Arguments(pos(i)?)),
                _ if guard => return Err(format!("unavailable guard observation {s}")),
                ("integer", Some(i)) => (Kind::Int, I::Integer(pos(i)?)),
                ("minimum", Some(i)) => (Kind::Int, I::Minimum(pos(i)?)),
                ("key", None) if eval == E::Container => (Kind::Type, I::ContainerKey),
                ("value", None) if eval == E::Container => (Kind::Type, I::ContainerValue),
                ("result", None) => (Kind::Type, I::Result),
                ("list", None) if fields.is_some() => (Kind::Seq, I::List),
                ("first_or_topic", None)
                    if matches!(eval, E::Operand { slot: false } | E::Arguments)
                        && spec.max == Some(1) =>
                {
                    (Kind::Type, I::FirstOrTopic)
                }
                _ => return Err(format!("unavailable observation {s}")),
            })
        })
    };
    let project = |target, op: &str, args: &[&str]| {
        let output = match target {
            Destination::List | Destination::Success => Kind::Seq,
            Destination::Minimum => Kind::Int,
            Destination::Result | Destination::CachedResult => Kind::Type,
        };
        application(op, args, output, false).map(|f| Project(target, f))
    };
    let mut measured = false;
    let mut cached = false;
    let mut seen = BTreeSet::new();
    let mut vars = BTreeSet::new();
    for words in body {
        let op = words.first().ok_or("missing operation")?;
        *at = op;
        if matches!(p.eval, E::Inputs { .. })
            && argument(&mut p.inputs, words, spec.min, spec.sig.args.len())?
        {
            continue;
        }
        if *op != "bind" && !seen.insert(op) {
            return Err(format!("duplicate operation {op}"));
        }
        let step = match words.as_slice() {
            ["terminate"] if spec.sig.ret == Ty::Never => {
                p.terminate = true;
                continue;
            }
            ["weak"] => {
                p.weak = true;
                continue;
            }
            ["single_value"] if spec.max == Some(1) => {
                p.single_value = true;
                continue;
            }
            ["fact", fact] if spec.max == Some(1) => {
                *at = fact;
                p.fact = Some(match (*fact, eval) {
                    ("defined" | "present", E::Operand { slot: true })
                        if spec.sig.ret == Ty::Bool =>
                    {
                        Fact::Probe {
                            defined: *fact == "defined",
                        }
                    }
                    ("text_length", E::Operand { slot: false })
                        if spec.sig.ret == Ty::Int.nullable() =>
                    {
                        Fact::TextLength
                    }
                    ("reference_kind", E::Operand { slot: false }) if spec.sig.ret == Ty::Str => {
                        Fact::ReferenceKind
                    }
                    _ => return Err(format!("invalid fact {fact}")),
                });
                continue;
            }
            ["core_only"] => {
                p.core_only = true;
                continue;
            }
            ["declared_when", op, args @ ..] if spec.sig.effects.is_some() => {
                p.declared_when = Some(application(op, args, Kind::Bool, true)?);
                continue;
            }
            ["effect_when", row, target, op, args @ ..] => {
                let escape = match *target {
                    "none" => None,
                    s => Some(pos(s
                        .strip_prefix("escape:")
                        .ok_or("invalid effect destination")?)?),
                };
                if escape.is_some_and(|i| i >= spec.min) {
                    return Err("effect destination is optional".into());
                }
                EffectWhen(
                    application(op, args, Kind::Bool, true)?,
                    effect(row)?,
                    escape,
                )
            }
            ["write_pairs", separators, punctuation, default, rest @ ..]
                if p.eval == E::Arguments && spec.max.is_none() && spec.min == 0 =>
            {
                let (pairs, tail) = rest.as_chunks::<2>();
                if !tail.is_empty() {
                    return Err("missing suffix type".into());
                }
                let mut suffixes = BTreeMap::new();
                for &[key, ty] in pairs {
                    if suffixes
                        .insert(key, signature::value(ty, &Names::new())?)
                        .is_some()
                    {
                        return Err(format!("duplicate suffix {key}"));
                    }
                }
                p.pairs = Some(Pairs {
                    separators,
                    punctuation,
                    default: signature::value(default, &Names::new())?,
                    suffixes,
                });
                continue;
            }
            ["test_context"] if spec.max == Some(0) => {
                p.test_context = true;
                continue;
            }
            ["numeric_literal", i, values @ ..] if !values.is_empty() => {
                p.numeric_literal = Some((pos(i)?, values.to_vec()));
                continue;
            }
            ["key_sequence"] if p.steps.iter().any(|s| matches!(s, Bind(_, true))) => {
                p.key_sequence = true;
                continue;
            }
            ["partition", pattern, source] => {
                p.partition = Some(Partition {
                    pattern: pos(pattern)?,
                    source: pos(source)?,
                    ..Partition::default()
                });
                continue;
            }
            ["numeric_parts", patterns @ ..] if !patterns.is_empty() => {
                p.partition
                    .as_mut()
                    .ok_or("missing partition")?
                    .numeric_parts = patterns.to_vec();
                continue;
            }
            ["normalized_prefix", count, patterns @ ..] if !patterns.is_empty() => {
                p.partition
                    .as_mut()
                    .ok_or("missing partition")?
                    .normalized_prefix = Some((positive(count)?, patterns.to_vec()));
                continue;
            }
            ["captured_literal"] => {
                p.partition
                    .as_mut()
                    .ok_or("missing partition")?
                    .captured_literal = true;
                continue;
            }
            ["text_at", i] => {
                p.text = Some(pos(i)?);
                continue;
            }
            ["result", op, args @ ..] if shape == Shape::Value => {
                project(Destination::Result, op, args)?
            }
            ["list_result", op, args @ ..] if fields.is_some() => {
                project(Destination::List, op, args)?
            }
            ["minimum", op, args @ ..] => project(Destination::Minimum, op, args)?,
            ["bind", var, "key" | "value"]
                if p.eval == E::Container
                    && spec.sig.vars.iter().any(|v| v == var)
                    && vars.insert(*var) =>
            {
                Bind(var, words[2] == "key")
            }
            ["preserve_records"] if p.eval == E::Container => PreserveRecords,
            ["key_at", slot]
                if seen.contains(&"on_success")
                    && p.steps.iter().any(|s| matches!(s, Bind(_, true))) =>
            {
                let index = positive(slot)? - 1;
                if fields.is_none_or(|len| index >= len) {
                    return Err("key position outside success list".into());
                }
                p.key_at = Some(index);
                continue;
            }
            ["text_path"] if matches!(p.eval, E::Sentinel(_)) => TextPath,
            ["cache", key, ty] if matches!(p.eval, E::Sentinel(_)) => {
                cached = true;
                Cache(key, signature::value(ty, &Names::new())?)
            }
            ["on_hit", "result", op, args @ ..] if cached => {
                project(Destination::CachedResult, op, args)?
            }
            ["on_success", op, args @ ..] if fields.is_some() => {
                project(Destination::Success, op, args)?
            }
            ["on_hit", "success"] if cached && seen.contains(&"on_success") => SuccessOnHit,
            ["scan", table, i, input] if shape == Shape::Value && pos(i)? < spec.min => {
                shape = Shape::Sequence;
                measured = true;
                Scan(
                    tables.get(table).ok_or("unknown alphabet")?.clone(),
                    pos(i)?,
                    pos(input)?,
                )
            }
            ["transform", op] if shape == Shape::Sequence => {
                measured = false;
                Transform(transform(op)?)
            }
            ["context", mode] if shape == Shape::Sequence => {
                shape = Shape::Context;
                Context(match *mode {
                    "measured" if measured => Projection::Measured,
                    "declared" => Projection::Declared,
                    name => {
                        Projection::Computed(projection::operator(name, &[Kind::Seq], Kind::Type)?)
                    }
                })
            }
            ["singleton"] if shape == Shape::Context => Singleton,
            _ => return Err(format!("unexpected operation {words:?}")),
        };
        p.steps.push(step);
    }
    if p.inputs.class.is_some() != p.inputs.tag.is_some()
        || p.inputs.tag.is_some() != p.inputs.instance.is_some()
        || p.inputs.reference.is_some() && p.inputs.reference != p.inputs.tag
    {
        return Err("incomplete class association".into());
    }
    if !matches!(shape, Shape::Context | Shape::Value)
        || (p.eval == E::Container && vars.len() != spec.sig.vars.len())
    {
        return Err("incomplete rule".into());
    }
    Ok(())
}

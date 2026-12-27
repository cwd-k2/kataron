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
    Array,
    Values,
    Context,
}

pub(super) fn compile(
    spec: &mut Builtin,
    program: &[Words],
    tables: &BTreeMap<&str, Arc<Alphabet>>,
) -> Result<(), String> {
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
    if let Some(eval) = input(&body[0], spec.min)? {
        p.eval = eval;
        body = &body[1..];
    }
    let mut shape = match p.eval {
        E::Array => Shape::Array,
        E::List => Shape::Sequence,
        _ => Shape::Value,
    };
    let mut next = 1;
    let mut store = None;
    let mut operands = BTreeMap::new();
    let bind = |vars: &mut BTreeMap<&'static str, (usize, Kind)>, name: &'static str, kind| {
        if !source::identifier(name) || vars.insert(name, (vars.len(), kind)).is_some() {
            return Err(format!("invalid operand {name}"));
        }
        Ok(())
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
                ("result", None) => (Kind::Type, I::Result),
                ("list", None) if fields.is_some() => (Kind::Seq, I::List),
                ("first_or_topic", None)
                    if matches!(eval, E::Arguments | E::MeasureText) && spec.max == Some(1) =>
                {
                    (Kind::Type, I::FirstOrTopic)
                }
                _ => return Err(format!("unavailable observation {s}")),
            })
        })
    };
    let mut measured = false;
    let mut cached = false;
    let mut seen = BTreeSet::new();
    let mut vars = BTreeSet::new();
    for words in body {
        let op = words.first().ok_or("missing operation")?;
        if matches!(p.eval, E::Inputs { .. })
            && argument(&mut p.inputs, words, spec.min, spec.sig.args.len())?
        {
            continue;
        }
        if !matches!(*op, "bind" | "number") && !seen.insert(op) {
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
            ["decimal_separator", point] => {
                p.partition.as_mut().ok_or("missing partition")?.decimal = Some(point);
                continue;
            }
            ["exponent_separator", values @ ..] if !values.is_empty() => {
                p.partition.as_mut().ok_or("missing partition")?.exponents = values.to_vec();
                continue;
            }
            ["text_at", i] => {
                p.text = Some(pos(i)?);
                continue;
            }
            ["result", op, args @ ..] if shape == Shape::Value => {
                Step::Project(application(op, args, Kind::Type, false)?)
            }
            ["list_result", op, args @ ..] if fields.is_some() => {
                ListResult(application(op, args, Kind::Seq, false)?)
            }
            ["minimum", op, args @ ..] => Minimum(application(op, args, Kind::Int, false)?),
            ["bind", var, "key" | "value"]
                if p.eval == E::Container
                    && spec.sig.vars.iter().any(|v| v == var)
                    && vars.insert(*var) =>
            {
                Bind(var, words[2] == "key")
            }
            ["preserve_records"] if p.eval == E::Container => PreserveRecords,
            ["on_pair"] if p.eval == E::Container => OnPair,
            ["text_path"] if matches!(p.eval, E::Sentinel(_)) => TextPath,
            ["cache", key, ty] if matches!(p.eval, E::Sentinel(_)) => {
                cached = true;
                Cache(key, signature::value(ty, &Names::new())?)
            }
            ["on_hit", "defined"] if cached => DefinedOnHit,
            ["on_success", op] if fields.is_some() => SuccessFields(transform(op)?),
            ["on_hit", "success"] if cached && seen.contains(&"on_success") => SuccessOnHit,
            ["number", i, var, default] if shape == Shape::Array && pos(i)? == next => {
                let default = if *default == "end" {
                    isize::MAX
                } else {
                    default.parse().map_err(|_| "invalid index default")?
                };
                bind(&mut operands, var, Kind::Int)?;
                next += 1;
                Number(next - 1, default)
            }
            ["rest", i, var]
                if shape == Shape::Array
                    && pos(i)? == next
                    && next + 1 == spec.sig.args.len()
                    && spec.max.is_none() =>
            {
                bind(&mut operands, "source", Kind::Seq)?;
                bind(&mut operands, var, Kind::Seq)?;
                shape = Shape::Values;
                Rest(next)
            }
            [action @ ("store" | "yield"), op, args @ ..] if shape == Shape::Values => {
                let f = projection::Application::bind(op, args, Kind::Seq, |name| {
                    let &(i, kind) = operands
                        .get(name)
                        .ok_or_else(|| format!("unknown operand {name}"))?;
                    Ok((kind, i))
                })?;
                if *action == "store" {
                    store = Some(f);
                    continue;
                }
                shape = Shape::Sequence;
                Publish(Change {
                    store: store.take().ok_or("missing store")?,
                    result: f,
                })
            }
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

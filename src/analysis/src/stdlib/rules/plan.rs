//! Validate operand positions and intermediate shapes before publishing a plan.
//! The sequence state enforces ordered reads and one write after a cut.
use super::*;
use Evaluation as E;
use Step::*;
use std::collections::BTreeSet;

fn input(words: &[&'static str], min: usize) -> Result<Option<E>, String> {
    Ok(Some(match words {
        ["text_list"] => E::TextList,
        ["probe", "defined" | "present"] => E::Probe {
            defined: words[1] == "defined",
        },
        ["reference_kind"] => E::ReferenceKind,
        ["measure_text"] => E::MeasureText,
        ["edit_text"] => E::EditText,
        ["label"] => E::Label,
        ["list"] => E::List,
        ["sentinel", key] => E::Sentinel(key),
        ["remove", "front" | "back"] => E::Remove {
            front: words[1] == "front",
        },
        _ if min == 0 => return Ok(None),
        ["insert", "front" | "back"] => E::Insert {
            front: words[1] == "front",
        },
        ["location"] => E::Location,
        ["array", "1"] => E::Array,
        ["container"] => E::Container,
        ["delete_slot"] => E::Delete,
        ["attach_class"] => E::AttachClass,
        ["open_handle", n, handle] if positive(n)? <= min && NOMINALS.contains(handle) => {
            E::Open(positive(n)?, handle)
        }
        ["write_buffer", n] if positive(n)? <= min => E::Buffer(positive(n)? - 1),
        _ => return Ok(None),
    }))
}

#[derive(PartialEq, Eq)]
enum Shape {
    Value,
    Sequence,
    Measured,
    Array,
    Replacement,
    Cut,
    Full,
    Stored,
    Context,
}

pub(super) fn compile(
    spec: &mut Builtin,
    program: &[Words],
    tables: &BTreeMap<&str, Alphabet>,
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
    let mut numbers = BTreeSet::new();
    let fields = match &spec.sig.ret {
        Ty::Context(_, list) => match &**list {
            Ty::Tuple(ts) => Some(ts.len()),
            _ => None,
        },
        _ => None,
    };
    let mut cached = false;
    let mut seen = BTreeSet::new();
    let mut vars = BTreeSet::new();
    for words in body {
        let op = words.first().ok_or("missing operation")?;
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
            ["local_args"] => {
                p.local_args = true;
                continue;
            }
            ["local_fresh"] => {
                p.local_fresh = true;
                continue;
            }
            ["effect_if_empty", row] => {
                p.empty_effect = Some(effect(row)?);
                continue;
            }
            ["maybe_code"] => {
                spec.sig.ret = Ty::open_code().nullable();
                continue;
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
            ["take_if_empty", n] if positive(n)? <= fields.unwrap_or_default() => {
                TakeIfEmpty(positive(n)?)
            }
            ["nullable_fields", "unless_local_frame"] if fields.is_some() => NullableOutsideFrame,
            ["propagate_undef"] => PropagateUndef,
            ["slice_bound", a, b, c] => Bound(pos(a)?, pos(b)?, pos(c)?),
            ["defined_at_zero", n] => DefinedAtZero(pos(n)?),
            ["write_at", row, n, i] if pos(i)? <= pos(n)? => {
                Write(positive(n)?, pos(i)?, effect(row)?)
            }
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
            ["on_success", "defined_fields"] if fields.is_some() => SuccessFields,
            ["on_hit", "success"] if cached && seen.contains(&"on_success") => SuccessOnHit,
            ["number", i] if shape == Shape::Array && pos(i)? == next => {
                numbers.insert(next);
                next += 1;
                Number(next - 1)
            }
            ["rest", i]
                if shape == Shape::Array
                    && pos(i)? == next
                    && next + 1 == spec.sig.args.len()
                    && spec.max.is_none() =>
            {
                shape = Shape::Replacement;
                Rest(next)
            }
            ["cut", start, len]
                if shape == Shape::Replacement
                    && numbers.contains(&pos(start)?)
                    && numbers.contains(&pos(len)?) =>
            {
                shape = Shape::Cut;
                Cut(pos(start)?, pos(len)?)
            }
            ["fill"] if shape == Shape::Cut => {
                shape = Shape::Full;
                Fill
            }
            ["store"] if shape == Shape::Full => {
                shape = Shape::Stored;
                Store
            }
            ["bytes", i] if shape == Shape::Value => {
                shape = Shape::Measured;
                Bytes(pos(i)?)
            }
            ["scan", table, i] if shape == Shape::Measured && pos(i)? < spec.min => {
                shape = Shape::Sequence;
                Scan(
                    tables.get(table).ok_or("unknown alphabet")?.clone(),
                    pos(i)?,
                )
            }
            ["reverse"] if shape == Shape::Sequence => Reverse,
            ["context", mode] if matches!(shape, Shape::Sequence | Shape::Stored) => {
                shape = Shape::Context;
                Context(match *mode {
                    "first" => Projection::First,
                    "last" => Projection::Last,
                    "declared" => Projection::Declared,
                    _ => return Err("invalid scalar projection".into()),
                })
            }
            ["singleton"] if shape == Shape::Context => Singleton,
            _ => return Err(format!("unexpected operation {words:?}")),
        };
        p.steps.push(step);
    }
    if !matches!(shape, Shape::Context | Shape::Value)
        || (p.eval == E::Container && vars.len() != spec.sig.vars.len())
    {
        return Err("incomplete rule".into());
    }
    Ok(())
}

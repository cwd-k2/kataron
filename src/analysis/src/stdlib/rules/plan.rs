//! Validate operand positions and intermediate shapes before publishing a plan.
//! The sequence state enforces ordered reads and one publication.
use super::*;
use crate::{prelude::OPERATORS, typeops::Kind};
use Evaluation as E;
use Step::*;
use std::collections::BTreeSet;
fn transform(name: &str) -> Result<Arc<Function>, String> {
    let f = OPERATORS
        .get(name)
        .ok_or_else(|| format!("unknown operator {name}"))?;
    if f.inputs != [Kind::Seq] || f.output != Kind::Seq {
        return Err("expected Seq -> Seq".into());
    }
    Ok(f.clone())
}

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
        ["inputs", mode @ ("scalar" | "list")] => E::Inputs {
            list: *mode == "list",
        },
        _ => return Ok(None),
    }))
}

// A position may have one input role. All destinations must exist on
// every valid call. A refinement requires a preceding definite write.
fn argument(inputs: &mut Inputs, words: &Words, min: usize, arity: usize) -> Result<bool, String> {
    let [op, index, rest @ ..] = words.as_slice() else {
        return Ok(false);
    };
    if !matches!(
        *op,
        "bare" | "reference" | "class" | "tag" | "instance" | "output" | "when_true"
    ) {
        return Ok(false);
    }
    let i = positive(index)? - 1;
    if i >= arity || i >= min && *op != "class" {
        return Err("unavailable input position".into());
    }
    let free = !inputs.outputs.contains_key(&i)
        && ![inputs.reference, inputs.bare, inputs.class].contains(&Some(i));
    match (*op, rest) {
        ("bare", []) if free && inputs.bare.is_none() => inputs.bare = Some(i),
        ("reference", []) if free && inputs.reference.is_none() => inputs.reference = Some(i),
        ("class", ["current"]) if free && inputs.class.is_none() => inputs.class = Some(i),
        ("tag", [])
            if inputs.reference == Some(i) && inputs.class.is_some() && inputs.tag.is_none() =>
        {
            inputs.tag = Some(i)
        }
        ("instance", []) if inputs.tag == Some(i) && inputs.instance.is_none() => {
            inputs.instance = Some(i)
        }
        ("output", [mode @ ("replace" | "possible"), ty]) if free => {
            inputs.outputs.insert(
                i,
                Output {
                    possible: *mode == "possible",
                    ty: signature::value(ty, &Names::new())?,
                    defined_on_true: false,
                },
            );
        }
        ("when_true", ["defined"]) => {
            let out = inputs.outputs.get_mut(&i).ok_or("no preceding write")?;
            if out.possible || out.defined_on_true {
                return Err("missing definite write or duplicate refinement".into());
            }
            out.defined_on_true = true;
        }
        _ => return Err(format!("invalid input role {words:?}")),
    }
    Ok(true)
}

#[derive(PartialEq, Eq)]
enum Shape {
    Value,
    Sequence,
    Measured,
    Array,
    Values,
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
    let mut registers = BTreeMap::new();
    let bind = |vars: &mut BTreeMap<&'static str, (usize, Kind)>, name: &'static str, kind| {
        if !source::identifier(name) || vars.insert(name, (vars.len(), kind)).is_some() {
            return Err(format!("invalid register {name}"));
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
        if !matches!(*op, "bind" | "number" | "compute" | "transform_list") && !seen.insert(op) {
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
            ["callback_inputs", i, class]
                if p.eval == E::Arguments && spec.max.is_some() && source::module_name(class) =>
            {
                p.callback_inputs = Some((pos(i)?, class));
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
            ["transform_list", cond, op] if fields.is_some() => {
                let condition = match *cond {
                    "empty" => Condition::Empty,
                    "unless_local_frame" => Condition::UnlessLocal,
                    _ => return Err("unknown input condition".into()),
                };
                TransformList(condition, transform(op)?)
            }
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
            ["on_success", op] if fields.is_some() => SuccessFields(transform(op)?),
            ["on_hit", "success"] if cached && seen.contains(&"on_success") => SuccessOnHit,
            ["number", i, var, default] if shape == Shape::Array && pos(i)? == next => {
                let default = if *default == "end" {
                    isize::MAX
                } else {
                    default.parse().map_err(|_| "invalid index default")?
                };
                bind(&mut registers, var, Kind::Index)?;
                next += 1;
                Number(next - 1, default)
            }
            ["rest", i, var]
                if shape == Shape::Array
                    && pos(i)? == next
                    && next + 1 == spec.sig.args.len()
                    && spec.max.is_none() =>
            {
                bind(&mut registers, "source", Kind::Seq)?;
                bind(&mut registers, var, Kind::Seq)?;
                shape = Shape::Values;
                Rest(next)
            }
            ["compute", var, name, args @ ..] if shape == Shape::Values => {
                let f = OPERATORS
                    .get(*name)
                    .ok_or_else(|| format!("unknown operator {name}"))?;
                if args.len() != f.inputs.len() {
                    return Err(format!("wrong arity for {name}"));
                }
                let mut indices = vec![];
                for (arg, kind) in args.iter().zip(&f.inputs) {
                    let &(index, actual) = registers
                        .get(*arg)
                        .ok_or_else(|| format!("unbound {arg}"))?;
                    if *kind != actual {
                        return Err(format!("{name} requires {kind:?} for {arg}"));
                    }
                    indices.push(index);
                }
                bind(&mut registers, var, f.output)?;
                Compute(f.clone(), indices)
            }
            ["store", var] if shape == Shape::Values => {
                let &(i, Kind::Seq) = registers.get(*var).ok_or("unbound storage value")? else {
                    return Err("expected sequence for storage".into());
                };
                shape = Shape::Stored;
                Store(i)
            }
            ["yield", var] if shape == Shape::Stored => {
                let &(i, Kind::Seq) = registers.get(*var).ok_or("unbound result")? else {
                    return Err("expected result sequence".into());
                };
                shape = Shape::Sequence;
                Yield(i)
            }
            ["bytes", i] if shape == Shape::Value => {
                shape = Shape::Measured;
                Bytes(pos(i)?)
            }
            ["scan", table, i] if shape == Shape::Measured && pos(i)? < spec.min => {
                shape = Shape::Sequence;
                measured = true;
                Scan(
                    tables.get(table).ok_or("unknown alphabet")?.clone(),
                    pos(i)?,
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
                        let f = OPERATORS.get(name).ok_or("unknown scalar projection")?;
                        if f.inputs != [Kind::Seq] || f.output != Kind::Type {
                            return Err("expected Seq -> Type".into());
                        }
                        Projection::Computed(f.clone())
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

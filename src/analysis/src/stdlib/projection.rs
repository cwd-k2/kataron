//! Bind observations once. Callers provide already evaluated values and
//! cannot acquire new effects or write authority through a projection.
use super::*;
use crate::types::reduction::{Kind, Value};

pub(super) fn operator(
    name: &str,
    inputs: &[Kind],
    output: Kind,
) -> Result<&'static Function, String> {
    Ok(shared_operator(name, inputs, output)?.as_ref())
}

pub(super) fn shared_operator(
    name: &str,
    inputs: &[Kind],
    output: Kind,
) -> Result<&'static Arc<Function>, String> {
    let f = crate::prelude::OPERATORS
        .get(name)
        .ok_or_else(|| format!("unknown static function {name}"))?;
    if f.inputs != inputs || f.output != output {
        return Err(format!("expected {inputs:?} -> {output:?} for {name}"));
    }
    Ok(f)
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Observation {
    Arity,
    Result,
    Argument(usize),
}

pub(crate) type Application<I = Observation> = crate::application::Application<'static, I>;
impl Application {
    pub(crate) fn apply_types(
        &self,
        arity: usize,
        result: &Ty,
        mut arg: impl FnMut(usize) -> Option<Ty>,
    ) -> Result<Ty, String> {
        self.try_run(|obs| {
            Some(match obs {
                Observation::Arity => Value::Int(isize::try_from(arity).ok()),
                Observation::Result => Value::Type(result.clone()),
                Observation::Argument(i) => Value::Type(arg(i)?),
            })
        })
        .ok_or("unavailable argument")?
        .and_then(Value::ty)
    }

    pub(super) fn link(
        name: &str,
        args: &[&str],
        min: usize,
        output: Kind,
    ) -> Result<Self, String> {
        Self::bind(name, args, output, |arg| {
            let (kind, obs) = match arg {
                "arity" => (Kind::Int, Observation::Arity),
                "result" => (Kind::Type, Observation::Result),
                _ => {
                    let index = arg
                        .strip_prefix("type:")
                        .and_then(|s| s.parse::<usize>().ok())
                        .filter(|i| (1..=min).contains(i))
                        .ok_or_else(|| format!("unavailable input {arg}"))?;
                    (Kind::Type, Observation::Argument(index - 1))
                }
            };
            Ok((kind, obs))
        })
    }
}
impl<I: Clone> Application<I> {
    pub(super) fn bind(
        name: &str,
        args: &[&str],
        output: Kind,
        mut classify: impl FnMut(&str) -> Result<(Kind, I), String>,
    ) -> Result<Self, String> {
        let (kinds, inputs): (Vec<_>, Vec<_>) = args
            .iter()
            .map(|arg| classify(arg))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .unzip();
        Self::new(name, operator(name, &kinds, output)?, inputs)
    }
    pub(crate) fn try_run(
        &self,
        mut observe: impl FnMut(I) -> Option<Value>,
    ) -> Option<Result<Value, String>> {
        self.run(|i, _| Ok(observe(i))).transpose()
    }
}

/// Read all three outputs before the caller can publish any update.
pub(crate) struct Transfer {
    pub after: Ty,
    pub result: Ty,
    pub minimum: usize,
}

impl Edit<'_> {
    pub(crate) fn apply(
        self,
        source: Ty,
        minimum: usize,
        tail: Option<(Ty, Vec<Option<isize>>)>,
    ) -> Result<Transfer, String> {
        let mut args = vec![Value::Seq(source)];
        let count = Value::Int(Some(minimum.try_into().map_err(|_| "length overflow")?));
        match (self.inputs, tail) {
            (EditInputs::Implicit { .. }, None) => args.push(count),
            (EditInputs::Variadic { prefix, .. }, Some((added, indices)))
                if indices.len() <= prefix =>
            {
                args.push(Value::Seq(added));
                args.push(count);
                if prefix != 0 {
                    args.push(Value::Int(Some(indices.len() as isize)));
                    args.extend(indices.into_iter().map(Value::Int));
                    args.resize(prefix + 4, Value::Int(None));
                }
            }
            _ => return Err("wrong edit inputs".into()),
        }
        let [Value::Seq(after), result, Value::Int(Some(n))] =
            self.projection.run(args)?.product()?
        else {
            return Err("invalid sequence transfer".into());
        };
        Ok(Transfer {
            after,
            result: result.ty()?,
            minimum: n.try_into().map_err(|_| "negative length")?,
        })
    }
}

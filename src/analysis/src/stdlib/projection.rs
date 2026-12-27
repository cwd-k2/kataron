//! Bind observations once. Callers provide already evaluated values and
//! cannot acquire new effects or write authority through a projection.
use super::*;
use crate::types::reduction::{Kind, Value};

pub(super) fn operator(
    name: &str,
    inputs: &[Kind],
    output: Kind,
) -> Result<&'static Function, String> {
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

#[derive(Clone, Debug)]
pub(crate) struct Application<I = Observation> {
    function: &'static Function,
    inputs: Vec<I>,
}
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
impl<I: Copy> Application<I> {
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
        Ok(Self {
            function: operator(name, &kinds, output)?,
            inputs,
        })
    }
    pub(crate) fn try_run(
        &self,
        observe: impl FnMut(I) -> Option<Value>,
    ) -> Option<Result<Value, String>> {
        let args = self
            .inputs
            .iter()
            .copied()
            .map(observe)
            .collect::<Option<_>>()?;
        Some(self.function.run(args))
    }
    pub(crate) fn run(&self, observe: impl FnMut(I) -> Value) -> Result<Value, String> {
        self.function
            .run(self.inputs.iter().copied().map(observe).collect())
    }
}

#[derive(Clone, Debug)]
pub(crate) enum IndexDefault {
    Literal(isize),
    FromSource(&'static Function),
}

#[derive(Clone, Debug)]
pub(crate) struct Edit {
    pub defaults: Vec<IndexDefault>,
    pub(super) store: Application<usize>,
    pub(super) result: Application<usize>,
}

impl Edit {
    pub(crate) fn apply(
        &self,
        source: Ty,
        indices: Vec<Option<isize>>,
        added: Ty,
    ) -> Result<(Ty, Ty), String> {
        let source = Value::Seq(source);
        let mut values = indices.into_iter().map(Value::Int).collect::<Vec<_>>();
        // Unknown provided arguments never take omitted-argument defaults.
        for default in &self.defaults[values.len()..] {
            values.push(match default {
                IndexDefault::Literal(n) => Value::Int(Some(*n)),
                IndexDefault::FromSource(f) => f.run(vec![source.clone()])?,
            });
        }
        values.extend([source, Value::Seq(added)]);
        let run = |f: &Application<usize>| f.run(|i| values[i].clone())?.ty();
        Ok((run(&self.store)?, run(&self.result)?))
    }
}

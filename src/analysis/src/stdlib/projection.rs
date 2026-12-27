//! Bind observations once. Callers provide already evaluated values and
//! cannot acquire new effects or write authority through a projection.
use super::*;
use crate::types::reduction::{Kind, Value};

pub(super) fn operator(name: &str, inputs: &[Kind], output: Kind) -> Result<Arc<Function>, String> {
    let f = crate::prelude::OPERATORS
        .get(name)
        .ok_or_else(|| format!("unknown static function {name}"))?;
    if f.inputs != inputs || f.output != output {
        return Err(format!("expected {inputs:?} -> {output:?} for {name}"));
    }
    Ok(f.clone())
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Observation {
    Arity,
    Result,
    Argument(usize),
}

#[derive(Clone, Debug)]
pub(crate) struct Application {
    function: Arc<Function>,
    inputs: Vec<Observation>,
}
impl Application {
    pub(super) fn link(
        name: &str,
        args: &[&str],
        min: usize,
        output: Kind,
    ) -> Result<Self, String> {
        let mut kinds = vec![];
        let mut inputs = vec![];
        for arg in args {
            let (kind, obs) = match *arg {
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
            kinds.push(kind);
            inputs.push(obs);
        }
        Ok(Self {
            function: operator(name, &kinds, output)?,
            inputs,
        })
    }
    pub(crate) fn run(&self, observe: impl FnMut(Observation) -> Value) -> Result<Value, String> {
        self.function
            .run(self.inputs.iter().copied().map(observe).collect())
    }
}

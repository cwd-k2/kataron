//! Typed static application. Each caller controls the source of its inputs.
use crate::types::reduction::{Function, Kind, Value};

#[derive(Clone, Debug)]
pub(crate) struct Application<'a, I> {
    function: &'a Function,
    inputs: Vec<I>,
}
impl<'a, I: Clone> Application<'a, I> {
    pub(crate) fn new(name: &str, function: &'a Function, inputs: Vec<I>) -> Result<Self, String> {
        if inputs.len() != function.inputs.len() {
            return Err(format!("wrong arity for {name}"));
        }
        Ok(Self { function, inputs })
    }
    pub(crate) fn pairs(&self) -> impl Iterator<Item = (I, &Kind)> {
        self.inputs.iter().cloned().zip(&self.function.inputs)
    }
    pub(crate) fn run(
        &self,
        mut read: impl FnMut(I, &Kind) -> Result<Option<Value>, String>,
    ) -> Result<Option<Value>, String> {
        let mut values = Vec::with_capacity(self.inputs.len());
        for (input, kind) in self.pairs() {
            let Some(value) = read(input, kind)? else {
                return Ok(None);
            };
            values.push(value)
        }
        self.function.run(values).map(Some)
    }
}

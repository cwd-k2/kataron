//! Closed, typed programs over values in the static language.
//! No parser, source sites, runtime storage, effects or proof authority.
mod primitive;
mod template;
pub use template::{Pattern, Template};
pub type Operators = std::collections::BTreeMap<String, Arc<Function>>;
use crate::Ty;
pub use primitive::{Primitive, elements};
use std::sync::Arc;

type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Type,
    Seq,
    Int,
    Str,
    Bool,
    Rule,
    Goal,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Type(Ty),
    Seq(Ty),
    Int(Option<isize>),
    Str(String),
    Bool(bool),
    Rule(kataron_logic::Clause),
    Goal(kataron_logic::Row),
}
impl Value {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Type(_) => Kind::Type,
            Self::Seq(_) => Kind::Seq,
            Self::Int(_) => Kind::Int,
            Self::Str(_) => Kind::Str,
            Self::Bool(_) => Kind::Bool,
            Self::Rule(_) => Kind::Rule,
            Self::Goal(_) => Kind::Goal,
        }
    }
    pub fn ty(self) -> Result<Ty> {
        match self {
            Self::Type(t) | Self::Seq(t) => Ok(t),
            _ => Err("expected a type or sequence result".into()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Literal(Value),
    Template(Template),
    Primitive(Primitive),
    Call(Arc<Function>),
    Construct(Arc<crate::Definition>),
    Map(Arc<Function>),
    Branch(Arc<Function>, Arc<Function>),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Instruction {
    pub action: Action,
    pub operands: Vec<usize>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Function {
    pub inputs: Vec<Kind>,
    pub output: Kind,
    pub code: Vec<Instruction>,
    pub result: usize,
    pub cost: usize,
}

impl Function {
    pub fn run(&self, mut values: Vec<Value>) -> Result<Value> {
        if !values
            .iter()
            .map(Value::kind)
            .eq(self.inputs.iter().copied())
        {
            return Err(format!("expected operands {:?}", self.inputs));
        }
        for instruction in &self.code {
            let args: Vec<_> = instruction
                .operands
                .iter()
                .map(|&i| values[i].clone())
                .collect();
            let value = match &instruction.action {
                Action::Literal(v) => v.clone(),
                Action::Template(t) => t.build(&args)?,
                Action::Primitive(op) => op.eval(args)?,
                Action::Call(f) => f.run(args)?,
                Action::Construct(f) => {
                    if f.params.len() != args.len()
                        || !f.requires.is_empty()
                        || !f.captures.is_empty()
                        || f.group_ends.len() != 1
                    {
                        return Err("expected closed unconstrained constructor".into());
                    }
                    let mut bindings = crate::Bindings::new();
                    for (param, arg) in f.params.iter().zip(args) {
                        let Value::Type(ty) = arg else {
                            return Err("expected type argument".into());
                        };
                        bindings.insert(param.clone(), ty);
                    }
                    Value::Type(f.instantiate(&bindings)?)
                }
                Action::Map(f) => {
                    let Some(Value::Seq(xs)) = args.into_iter().next() else {
                        return Err("expected sequence".into());
                    };
                    let map = |t| f.run(vec![Value::Type(t)])?.ty();
                    Value::Seq(match xs {
                        Ty::Tuple(items) => {
                            Ty::Tuple(items.into_iter().map(map).collect::<Result<_>>()?)
                        }
                        Ty::Array(item) => map(*item)?.array(),
                        _ => return Err("expected sequence".into()),
                    })
                }
                Action::Branch(yes, no) => {
                    let [Value::Bool(condition)] = args.as_slice() else {
                        return Err("expected a known condition".into());
                    };
                    let branch = if *condition { yes } else { no };
                    branch.run(values.clone())?
                }
            };
            values.push(value);
        }
        Ok(values.swap_remove(self.result))
    }
}

// Preserve iterator evidence only if the output is a permutation of
// the original sequence. Never infer this from a library operator name.
impl Function {
    pub fn permutes_input(&self) -> bool {
        if self.inputs != [Kind::Seq] {
            return false;
        }
        let mut reg = self.result;
        while reg > 0 {
            let instruction = &self.code[reg - 1];
            match &instruction.action {
                Action::Primitive(Primitive::Reverse) => (),
                Action::Call(f) if f.permutes_input() => (),
                _ => return false,
            }
            reg = instruction.operands[0];
        }
        true
    }
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Type => "Type",
            Self::Seq => "Seq<Type>",
            Self::Int => "Int",
            Self::Str => "Str",
            Self::Bool => "Bool",
            Self::Rule => "Rule",
            Self::Goal => "Goal",
        }
    }
}
impl Function {
    pub fn notation(&self) -> String {
        let args = self
            .inputs
            .iter()
            .map(|k| k.label())
            .collect::<Vec<_>>()
            .join(", ");
        format!("({args}) -> {}", self.output.label())
    }
}

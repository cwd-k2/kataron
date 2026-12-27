//! Pure type transformations. No source sites, effects, storage, or proof
//! authority. Names and intermediate variables are resolved before use.
mod primitive;
use crate::{source, types::Ty};
use primitive::Primitive;
pub(crate) use primitive::elements;
use std::{collections::BTreeMap, sync::Arc};

type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    Type,
    Seq,
    Index,
    Key,
}
#[derive(Clone, Debug)]
pub(crate) enum Value {
    Type(Ty),
    Seq(Ty),
    Index(Option<isize>),
    Key(String),
}
impl Value {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Type(_) => Kind::Type,
            Self::Seq(_) => Kind::Seq,
            Self::Index(_) => Kind::Index,
            Self::Key(_) => Kind::Key,
        }
    }
    pub fn ty(self) -> Result<Ty> {
        match self {
            Self::Type(t) | Self::Seq(t) => Ok(t),
            _ => Err("expected a type or sequence result".into()),
        }
    }
}

#[derive(Clone, Debug)]
enum Action {
    Literal(Value),
    Primitive(Primitive),
    Call(Arc<Function>),
}

#[derive(Debug)]
struct Instruction {
    action: Action,
    operands: Vec<usize>,
}
#[derive(Debug)]
pub(crate) struct Function {
    pub inputs: Vec<Kind>,
    pub output: Kind,
    code: Vec<Instruction>,
    result: usize,
    cost: usize,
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
            let args = instruction
                .operands
                .iter()
                .map(|&i| values[i].clone())
                .collect();
            let value = match &instruction.action {
                Action::Literal(v) => v.clone(),
                Action::Primitive(op) => op.eval(args)?,
                Action::Call(f) => f.run(args)?,
            };
            values.push(value);
        }
        Ok(values.swap_remove(self.result))
    }
}

pub(crate) type Operators = BTreeMap<String, Arc<Function>>;
pub(crate) struct Definition<'a> {
    pub head: Vec<&'a str>,
    pub body: Vec<Vec<&'a str>>,
}

// Link in dependency order. A body cannot recursively invoke itself, even
// indirectly. Bound expanded cost as well as the number of written steps.
pub(crate) fn link(definitions: Vec<Definition<'_>>, mut scope: Operators) -> Result<Operators> {
    if definitions.len() > 256 {
        return Err("too many type operators".into());
    }
    let mut pending = BTreeMap::new();
    for def in definitions {
        let ["operator", name, ..] = def.head.as_slice() else {
            return Err("invalid operator".into());
        };
        let name = *name;
        if !source::module_name(name)
            || Primitive::parse(name).is_some()
            || scope.contains_key(name)
            || pending.insert(name, def).is_some()
        {
            return Err(format!("invalid or duplicate operator {name}"));
        }
    }
    while !pending.is_empty() {
        let ready = pending
            .iter()
            .find(|(_, def)| {
                def.body.iter().all(
                    |line| !matches!(line.as_slice(),["let",_,op,..] if pending.contains_key(*op)),
                )
            })
            .map(|(&name, _)| name)
            .ok_or("recursive type operator")?;
        let definition = pending.remove(ready).unwrap();
        let f = compile(&definition, &scope).map_err(|err| format!("{ready}: {err}"))?;
        scope.insert(ready.into(), Arc::new(f));
    }
    Ok(scope)
}

fn compile(def: &Definition<'_>, scope: &Operators) -> Result<Function> {
    let ["operator", _, params @ ..] = def.head.as_slice() else {
        return Err("missing operator name".into());
    };
    if params.len() > 16 || def.body.len() > 32 {
        return Err("operator size limit".into());
    }
    let mut slots = BTreeMap::new();
    let mut inputs = vec![];
    for param in params {
        let (name, kind) = param.split_once(':').ok_or("expected name:kind")?;
        let kind = match kind {
            "Seq" => Kind::Seq,
            "Type" => Kind::Type,
            "Index" => Kind::Index,
            "Key" => Kind::Key,
            _ => return Err(format!("unknown kind {kind}")),
        };
        if !source::identifier(name) || slots.insert(name, (slots.len(), kind)).is_some() {
            return Err(format!("invalid parameter {name}"));
        }
        inputs.push(kind);
    }
    let (last, body) = def.body.split_last().ok_or("empty operator")?;
    let mut code = vec![];
    let mut cost = 1;
    for line in body {
        if let ["const", var, kind, literal] = line.as_slice() {
            let value = match *kind {
                "Index" => {
                    Value::Index(Some(literal.parse().map_err(|_| "invalid index literal")?))
                }
                "Key" => Value::Key(literal.to_string()),
                _ => return Err("unsupported constant kind".into()),
            };
            if !source::identifier(var) || slots.insert(*var, (slots.len(), value.kind())).is_some()
            {
                return Err(format!("invalid binding {var}"));
            }
            cost += 1;
            if cost > 128 {
                return Err("operator expansion limit".into());
            }
            code.push(Instruction {
                action: Action::Literal(value),
                operands: vec![],
            });
            continue;
        }
        let ["let", var, name, args @ ..] = line.as_slice() else {
            return Err("expected let".into());
        };
        let action = if let Some(op) = Primitive::parse(name) {
            Action::Primitive(op)
        } else {
            Action::Call(
                scope
                    .get(*name)
                    .ok_or_else(|| format!("unknown operation {name}"))?
                    .clone(),
            )
        };
        let (kinds, output) = match &action {
            Action::Literal(_) => unreachable!(),
            Action::Primitive(op) => {
                cost += 1;
                op.signature()
            }
            Action::Call(f) => {
                cost += f.cost;
                (f.inputs.as_slice(), f.output)
            }
        };
        if cost > 128 {
            return Err("operator expansion limit".into());
        }
        if kinds.len() != args.len() {
            return Err(format!("{name} expects {} arguments", kinds.len()));
        }
        let mut operands = vec![];
        for (arg, expected) in args.iter().zip(kinds) {
            let &(index, kind) = slots
                .get(arg)
                .ok_or_else(|| format!("unbound value {arg}"))?;
            if kind != *expected {
                return Err(format!("{name}: expected {expected:?}, received {kind:?}"));
            }
            operands.push(index);
        }
        if !source::identifier(var) || slots.insert(*var, (slots.len(), output)).is_some() {
            return Err(format!("invalid binding {var}"));
        }
        code.push(Instruction { action, operands });
    }
    let ["return", value] = last.as_slice() else {
        return Err("missing operator result".into());
    };
    let &(result, output) = slots.get(value).ok_or("unbound result")?;
    Ok(Function {
        inputs,
        output,
        code,
        result,
        cost,
    })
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

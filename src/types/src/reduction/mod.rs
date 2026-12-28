//! Closed, typed programs over values in the static language.
//! No parser, source sites, runtime storage, effects or proof authority.
mod builder;
pub use builder::Program;
mod primitive;
mod template;
pub use template::{Pattern, Template};
pub type Operators = std::collections::BTreeMap<String, Arc<Function>>;
use crate::Ty;
pub use primitive::{Primitive, elements};
use std::sync::Arc;

type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Kind {
    Effect,
    Product(Vec<Kind>),
    Arrow(Arc<Signature>),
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
    Effect(crate::Effects),
    Product(Vec<Value>),
    Function(Arc<Function>),
    Type(Ty),
    Seq(Ty),
    Int(Option<isize>),
    Str(String),
    Bool(bool),
    Rule {
        clause: kataron_logic::Clause,
        // A template has no owner until the first module binding. Copies
        // retain that origin independently of any explicit proof label.
        owner: Option<String>,
    },
    Goal(kataron_logic::Row),
}
impl Ty {
    pub fn constant(value: Value) -> Self {
        Self::Static(Box::new(crate::Static::Constant(value)))
    }

    pub fn as_constant(&self) -> Option<&Value> {
        if let Self::Static(term) = self
            && let crate::Static::Constant(value) = term.as_ref()
        {
            Some(value)
        } else {
            None
        }
    }
}

impl Value {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Function(f) => f.kind(),
            Self::Effect(_) => Kind::Effect,
            Self::Product(items) => Kind::Product(items.iter().map(Value::kind).collect()),
            Self::Type(_) => Kind::Type,
            Self::Seq(_) => Kind::Seq,
            Self::Int(_) => Kind::Int,
            Self::Str(_) => Kind::Str,
            Self::Bool(_) => Kind::Bool,
            Self::Rule { .. } => Kind::Rule,
            Self::Goal(_) => Kind::Goal,
        }
    }
    pub fn product<const N: usize>(self) -> Result<[Value; N]> {
        let Self::Product(items) = self else {
            return Err("expected product".into());
        };
        items
            .try_into()
            .map_err(|_| format!("expected {N} results"))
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
    Instantiate(Arc<crate::Definition>),
    Primitive(Primitive),
    Apply,
    Product,
    Project(usize),
    Close(Arc<Function>),
    Branch(Arc<Function>, Arc<Function>),
}

#[derive(Debug, PartialEq, Eq)]
struct Instruction {
    action: Action,
    operands: Vec<usize>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Signature {
    pub inputs: Vec<Kind>,
    pub output: Kind,
}

#[derive(Debug, PartialEq, Eq)]
struct Body {
    code: Vec<Instruction>,
    result: usize,
    environment: Vec<Kind>,
}

/// Every callable has one argument group. A later group is a returned closure.
/// Captured registers precede formal parameters in the checked body.
#[derive(Debug, PartialEq, Eq)]
pub struct Function {
    signature: Arc<Signature>,
    body: Arc<Body>,
    captures: Vec<Value>,
    cost: usize,
}

impl std::ops::Deref for Function {
    type Target = Signature;
    fn deref(&self) -> &Signature {
        &self.signature
    }
}

/// Higher-order calls, structural substitution, maps and branches share one
/// budget, even when substitution calls back into a computed type function.
pub(crate) struct Budget {
    remaining: usize,
    depth: usize,
}

impl Budget {
    pub(crate) fn new() -> Self {
        Self {
            remaining: 65_536,
            depth: 0,
        }
    }

    fn step(&mut self) -> Result<()> {
        self.remaining = self
            .remaining
            .checked_sub(1)
            .ok_or("static expansion limit")?;
        Ok(())
    }

    pub(crate) fn call(&mut self, f: &Function, args: Vec<Value>) -> Result<Value> {
        if self.depth >= 64 {
            return Err("static expansion limit".into());
        }
        self.step()?;
        self.depth += 1;
        let result = f.evaluate(args, self);
        self.depth -= 1;
        result
    }
}

impl Function {
    pub fn structural(def: crate::Definition) -> Option<Arc<Self>> {
        Program::structural(def).ok()
    }

    pub fn kind(&self) -> Kind {
        Kind::Arrow(self.signature.clone())
    }

    pub fn run(&self, args: Vec<Value>) -> Result<Value> {
        Budget::new().call(self, args)
    }

    fn evaluate(&self, args: Vec<Value>, budget: &mut Budget) -> Result<Value> {
        if !args.iter().map(Value::kind).eq(self.inputs.iter().cloned()) {
            return Err(format!("expected operands {:?}", self.inputs));
        }
        let Body {
            code,
            result,
            environment,
        } = self.body.as_ref();
        if environment.len() != self.captures.len() {
            return Err("missing static environment".into());
        }
        let mut values = self.captures.clone();
        values.extend(args);
        for instruction in code {
            budget.step()?;
            let args: Vec<_> = instruction
                .operands
                .iter()
                .map(|&i| values[i].clone())
                .collect();
            let value = match &instruction.action {
                Action::Literal(v) => v.clone(),
                Action::Template(t) => t.build(&args)?,
                Action::Instantiate(def) => {
                    let mut bindings = def.lexical_bindings();
                    for (name, arg) in def.params.iter().zip(args) {
                        let ty = match arg {
                            Value::Type(Ty::Void | Ty::Storage(_)) => {
                                return Err("expected a scalar type argument".into());
                            }
                            Value::Type(ty) => ty,
                            value => Ty::constant(value),
                        };
                        bindings.insert(name.clone(), ty);
                    }
                    Value::Type(def.instantiate_in(&bindings, budget)?)
                }
                Action::Primitive(op) => op.eval(args, budget)?,
                Action::Product => Value::Product(args),
                Action::Project(i) => {
                    let Some(Value::Product(mut items)) = args.into_iter().next() else {
                        return Err("expected product".into());
                    };
                    items.swap_remove(*i)
                }
                Action::Apply => {
                    let mut args = args.into_iter();
                    let Some(Value::Function(f)) = args.next() else {
                        return Err("expected a function".into());
                    };
                    budget.call(&f, args.collect())?
                }
                Action::Close(f) => Value::Function(Arc::new(Self {
                    signature: f.signature.clone(),
                    body: f.body.clone(),
                    captures: args,
                    cost: f.cost,
                })),
                Action::Branch(yes, no) => {
                    let [Value::Bool(condition)] = args.as_slice() else {
                        return Err("expected a known condition".into());
                    };
                    let branch = if *condition { yes } else { no };
                    budget.call(branch, values.clone())?
                }
            };
            if matches!(&value, Value::Type(t) | Value::Seq(t) if !t.within_budget()) {
                return Err("type expansion limit".into());
            }
            values.push(value);
        }
        Ok(values.swap_remove(*result))
    }

    // Iterator evidence depends on the checked computation, never a library name.
    pub fn permutes_input(&self) -> bool {
        let Body {
            code,
            result,
            environment,
        } = self.body.as_ref();
        if !environment.is_empty() || self.inputs != [Kind::Seq] {
            return false;
        }
        let mut reg = *result;
        while reg > 0 {
            let instruction = &code[reg - 1];
            match (&instruction.action, instruction.operands.as_slice()) {
                (Action::Primitive(Primitive::Reverse), [arg]) => reg = *arg,
                (Action::Apply, [callee, arg])
                    if *callee > 0
                        && matches!(&code[*callee-1].action, Action::Literal(Value::Function(f)) if f.permutes_input()) =>
                {
                    reg = *arg
                }
                _ => return false,
            }
        }
        true
    }
}

impl Kind {
    pub fn check_size(&self) -> Result<()> {
        fn fits(k: &Kind, budget: &mut usize, depth: usize) -> bool {
            if depth > 48 || *budget == 0 {
                return false;
            }
            *budget -= 1;
            let mut child = |item: &Kind| fits(item, budget, depth + 1);
            match k {
                Kind::Arrow(sig) => sig.inputs.iter().all(&mut child) && child(&sig.output),
                Kind::Product(items) => items.iter().all(child),
                _ => true,
            }
        }
        if fits(self, &mut 2048, 0) {
            Ok(())
        } else {
            Err("static classification expansion limit".into())
        }
    }

    pub fn arrow(inputs: Vec<Kind>, output: Kind) -> Self {
        Self::Arrow(Arc::new(Signature { inputs, output }))
    }
    pub fn label(&self) -> String {
        match self {
            Self::Arrow(signature) => return signature.notation(),
            Self::Product(items) => {
                return format!(
                    "({})",
                    items.iter().map(Kind::label).collect::<Vec<_>>().join(", ")
                );
            }
            Self::Type => "Type",
            Self::Effect => "Effect",
            Self::Seq => "Seq<Type>",
            Self::Int => "Int",
            Self::Str => "Str",
            Self::Bool => "Bool",
            Self::Rule => "Rule",
            Self::Goal => "Goal",
        }
        .into()
    }
}
impl Signature {
    pub fn notation(&self) -> String {
        let args = self
            .inputs
            .iter()
            .map(Kind::label)
            .collect::<Vec<_>>()
            .join(", ");
        format!("({args}) -> {}", self.output.label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Definition;

    #[test]
    fn structural_callbacks_consume_the_callers_budget() {
        let callback = Function::structural(Definition::new(
            vec!["T".into()],
            Ty::Var("T".into()).array(),
            vec![],
        ))
        .unwrap();
        let apply = Function::structural(Definition::new(
            vec!["^F".into()],
            Ty::Apply("^F".into(), vec![Ty::Int]),
            vec![],
        ))
        .unwrap();
        let args = vec![Value::Function(callback)];
        let mut budget = Budget {
            remaining: 3,
            depth: 0,
        };
        assert_eq!(
            budget.call(&apply, args.clone()).unwrap_err(),
            "static expansion limit"
        );
        assert_eq!(budget.remaining, 0);
        assert_eq!(budget.depth, 0);
        assert_eq!(apply.run(args).unwrap(), Value::Type(Ty::Int.array()));
    }
}

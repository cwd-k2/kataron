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
    Rule(kataron_logic::Clause),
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
            Self::Rule(_) => Kind::Rule,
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
enum Body {
    Code {
        code: Vec<Instruction>,
        result: usize,
        environment: Vec<Kind>,
    },
    Structural(crate::Definition),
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

impl Function {
    fn program(
        inputs: Vec<Kind>,
        output: Kind,
        code: Vec<Instruction>,
        result: usize,
        cost: usize,
        environment: Vec<Kind>,
    ) -> Arc<Self> {
        Arc::new(Self {
            signature: Arc::new(Signature { inputs, output }),
            body: Arc::new(Body::Code {
                code,
                result,
                environment,
            }),
            captures: vec![],
            cost,
        })
    }

    pub fn structural(def: crate::Definition) -> Option<Arc<Self>> {
        if !def.requires.is_empty()
            || def.group_ends.last() != Some(&def.params.len())
            || !def.group_ends.is_sorted()
            || def.group_ends.len() > 32
            || def.params.iter().any(|p| p.starts_with(['!', '.', '?']))
            || matches!(def.body, Ty::Static(_) | Ty::EffectSet(_))
        {
            return None;
        }
        let mut groups = def
            .groups()
            .map(|group| {
                group
                    .iter()
                    .map(|param| {
                        let arity = param.bytes().take_while(|b| *b == b'^').count();
                        if arity == 0 {
                            Kind::Type
                        } else {
                            Kind::arrow(vec![Kind::Type; arity], Kind::Type)
                        }
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        let mut end = def.params.len();
        let last = groups.pop()?;
        let function_prefix = groups.iter().flatten().cloned().collect::<Vec<_>>();
        end -= last.len();
        let mut function = Arc::new(Self {
            signature: Arc::new(Signature {
                inputs: last,
                output: Kind::Type,
            }),
            body: Arc::new(Body::Structural(def)),
            captures: vec![],
            cost: 1,
        });
        for inputs in groups.into_iter().rev() {
            let output = function.kind();
            let cost = function.cost + 1;
            let close = Instruction {
                action: Action::Close(function),
                operands: (0..end).collect(),
            };
            let start = end - inputs.len();
            let environment = function_prefix[..start].to_vec();
            function = Self::program(inputs, output, vec![close], end, cost, environment);
            end = start;
        }
        Some(function)
    }

    pub fn kind(&self) -> Kind {
        Kind::Arrow(self.signature.clone())
    }

    pub fn run(&self, args: Vec<Value>) -> Result<Value> {
        self.evaluate(args, &mut 65536, 0)
    }

    // Higher-order calls, sequence traversals and branches share a single budget.
    fn evaluate(&self, args: Vec<Value>, fuel: &mut usize, depth: usize) -> Result<Value> {
        if depth >= 64 || *fuel == 0 {
            return Err("static expansion limit".into());
        }
        *fuel -= 1;
        if !args.iter().map(Value::kind).eq(self.inputs.iter().cloned()) {
            return Err(format!("expected operands {:?}", self.inputs));
        }
        let (code, result) = match self.body.as_ref() {
            Body::Code {
                code,
                result,
                environment,
            } => {
                if environment.len() != self.captures.len() {
                    return Err("missing static environment".into());
                }
                (code, result)
            }
            Body::Structural(def) => {
                if self.captures.len() + args.len() != def.params.len() {
                    return Err("missing static environment".into());
                }
                let mut bindings = def.lexical_bindings();
                for (name, arg) in def
                    .params
                    .iter()
                    .zip(self.captures.iter().cloned().chain(args))
                {
                    bindings.insert(
                        name.clone(),
                        match arg {
                            Value::Type(ty) => ty,
                            value => Ty::constant(value),
                        },
                    );
                }
                return Ok(Value::Type(def.instantiate(&bindings)?));
            }
        };
        let mut values = self.captures.clone();
        values.extend(args);
        for instruction in code {
            *fuel = fuel.checked_sub(1).ok_or("static expansion limit")?;
            let args: Vec<_> = instruction
                .operands
                .iter()
                .map(|&i| values[i].clone())
                .collect();
            let value = match &instruction.action {
                Action::Literal(v) => v.clone(),
                Action::Template(t) => t.build(&args)?,
                Action::Primitive(op) => op.eval(args, fuel, depth + 1)?,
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
                    f.evaluate(args.collect(), fuel, depth + 1)?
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
                    branch.evaluate(values.clone(), fuel, depth + 1)?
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
        let Body::Code { code, result, .. } = self.body.as_ref() else {
            return false;
        };
        if !self.captures.is_empty() || self.inputs != [Kind::Seq] {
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

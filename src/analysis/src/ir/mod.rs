//! One executable IR. Operands are ordered, with an origin for each node.
//! The source frontend keeps exact sites for diagnostics and rule providers.
//! The Perl frontend uses indices in a postorder stream until linking.
mod arguments;
mod iteration;
pub(crate) use iteration::Iteration;
mod perl;
pub(crate) use arguments::{ParameterSetup, is_arguments, single_value, ungroup, value_site};
mod source;
use crate::syntax::Expr;
pub(crate) use perl::Compiled;
pub(crate) use source::lower as source_instruction;
use std::collections::HashMap;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Op<'a> {
    Block,
    Read(&'a str),
    Number(&'a str),
    String(&'a str),
    Bool(bool),
    Undef,
    Unary(&'a str),
    Binary(&'a str),
    Builtin(&'a str),
    Call(&'a str),
    ArrayRef,
    HashRef,
    Declare,
    Assign(&'a str),
    Return,
    Branch { inverted: bool, statement: bool },
    Select,
    // Constructs requiring additional source metadata, e.g. a method
    // invocation, are handled by the source-specific adapters.
    Source,
}

#[derive(Clone)]
pub struct Instruction<'a, T> {
    pub op: Op<'a>,
    pub inputs: Vec<T>,
}

pub type Inst<'a> = Instruction<'a, Expr<'a>>;

#[derive(Default)]
pub struct Program<'a> {
    code: HashMap<usize, Inst<'a>>,
    pads: HashMap<usize, usize>,
    pub compiled: Vec<String>,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Binding {
    Named(String),
    Pad(usize),
}

impl<'a> Program<'a> {
    // The checker restores its environment at each sub boundary. PAD
    // offsets are local to that environment, even across recursive calls.
    pub(crate) fn binding(&self, var: Expr<'_>) -> Binding {
        match self.pads.get(&var.id()) {
            Some(&slot) => Binding::Pad(slot),
            None => Binding::Named(var.text().into()),
        }
    }

    pub(crate) fn lower(sites: &[(&str, Expr<'a>)], file: &str, compiled: &'a Compiled) -> Self {
        let mut program = Self::default();
        for &(pkg, sub) in sites {
            let (Some(name), Some(body)) = (sub.field("name"), sub.field("body")) else {
                continue;
            };
            let id = crate::source::qualify(pkg, name.text());
            if let Some(linked) = compiled.link(file, &id, sub, body) {
                program.pads.extend(linked.pads);
                program.code.extend(linked.code);
                program.compiled.push(id);
                continue;
            }
            let mut pending = vec![body];
            while let Some(site) = pending.pop() {
                let inst = source::lower(site);
                pending.extend(inst.inputs.iter().copied());
                program.code.insert(site.id(), inst);
            }
        }
        program
    }

    pub fn instruction<'s>(&'s self, site: Expr<'s>) -> std::borrow::Cow<'s, Inst<'s>> {
        match self.code.get(&site.id()) {
            Some(inst) => std::borrow::Cow::Borrowed(inst),
            None => std::borrow::Cow::Owned(source::lower(site)),
        }
    }
}

// The same vocabulary is used in the OP reader and the proof writer.
const BINARY: &[(&str, &str)] = &[
    ("==", "eq"),
    ("!=", "ne"),
    ("<", "lt"),
    ("<=", "le"),
    (">", "gt"),
    (">=", "ge"),
    ("eq", "seq"),
    ("ne", "sne"),
    ("lt", "slt"),
    ("le", "sle"),
    ("gt", "sgt"),
    ("ge", "sge"),
    ("+", "add"),
    ("-", "subtract"),
    ("*", "multiply"),
    ("/", "divide"),
    ("%", "modulo"),
    ("**", "pow"),
    ("&&", "and"),
    ("||", "or"),
    ("//", "dor"),
];
fn binary_symbol(name: &str) -> Option<&'static str> {
    BINARY.iter().find(|(_, op)| *op == name).map(|(s, _)| *s)
}
pub fn binary_name(symbol: &str) -> Option<&'static str> {
    BINARY.iter().find(|(s, _)| *s == symbol).map(|(_, op)| *op)
}

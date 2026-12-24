//! Decode a single structural OP tree independently of source parsing.
//! Never treat an unknown opcode as a no-op or import a partial function.
use super::{Inst, Instruction, Op, Program};
use crate::{index, syntax::Expr};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(crate) struct Compiled(HashMap<String, HashMap<String, Vec<Record>>>);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    version: u32,
    functions: Vec<Function>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Function {
    file: String,
    function: String,
    ops: Vec<Record>,
}

// XS emits compact arrays with optional constant/PAD operands.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    name: String,
    arity: usize,
    #[serde(default)]
    value: Option<String>,
    #[serde(default)]
    slot: Option<usize>,
    #[serde(default)]
    attribute: Option<String>,
}

impl Compiled {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn parse(json: &[u8]) -> Result<Self, String> {
        let batch: Batch =
            serde_json::from_slice(json).map_err(|e| format!("invalid Perl OP input: {e}"))?;
        if batch.version != 1 {
            return Err("unsupported Perl OP version".into());
        }
        let mut files = Self::default();
        for f in batch.functions {
            if files
                .0
                .entry(f.file)
                .or_default()
                .insert(f.function, f.ops)
                .is_some()
            {
                return Err("duplicate Perl OP body".into());
            }
        }
        Ok(files)
    }

    pub fn link<'a>(
        &'a self,
        file: &str,
        id: &str,
        sub: Expr<'a>,
        body: Expr<'a>,
    ) -> Option<Program<'a>> {
        let rows = self.0.get(file)?.get(id)?;
        lower(rows)?.link(sub, body)
    }
}

struct Body<'a> {
    params: &'a [Record],
    ops: Vec<Instruction<'a, usize>>,
    rows: &'a [Record],
}

fn lower(rows: &[Record]) -> Option<Body<'_>> {
    let count = rows.iter().take_while(|r| r.name == "param").count();
    let mut slots = HashMap::new();
    let mut names = HashSet::new();

    let mut stack: Vec<usize> = vec![];
    let mut ops: Vec<Instruction<'_, usize>> = vec![];
    for row in rows {
        let inputs = stack.split_off(stack.len().checked_sub(row.arity)?);
        let op = match (row.name.as_str(), row.arity) {
            ("param" | "my", 0) => {
                let name = row.value.as_deref()?;
                let slot = row.slot?;
                if slot == 0 || !names.insert(name) || slots.insert(slot, name).is_some() {
                    return None;
                }
                if row.name == "param" {
                    if !ops.is_empty() {
                        return None;
                    }
                    continue;
                }
                Op::Declare
            }
            ("padsv", 0) => {
                let name = *slots.get(&row.slot?)?;
                if row.value.as_deref() != Some(name) {
                    return None;
                }
                Op::Read(name)
            }
            ("undef", 0) => Op::Undef,
            ("true" | "false", 0) => Op::Bool(row.name == "true"),
            ("string", 0) => Op::String(row.value.as_deref()?),
            ("const", 0) => Op::Number(row.value.as_deref()?),
            ("block", _) => Op::Block,
            ("return", _) => Op::Return,
            ("anonlist", _) => Op::ArrayRef,
            ("anonhash", _) => Op::HashRef,
            ("entersub", _) => Op::Call(row.value.as_deref()?),
            ("assign", 2) => Op::Assign("="),
            ("defined" | "length" | "uc" | "lc" | "int" | "sqrt" | "ord" | "ref", 1) => {
                Op::Builtin(&row.name)
            }
            ("not", 1) => Op::Unary("!"),
            ("negate", 1) => Op::Unary("-"),
            ("cond_expr", 3) if ops[inputs[1]].op == Op::Block => Op::Branch {
                inverted: false,
                statement: true,
            },
            ("cond_expr", 3) => Op::Select,
            ("and" | "or", 2) if matches!(ops[inputs[1]].op, Op::Block | Op::Return) => {
                Op::Branch {
                    inverted: row.name == "or",
                    statement: ops[inputs[1]].op == Op::Block,
                }
            }
            (name, 2) => Op::Binary(super::binary_symbol(name)?),
            _ => return None,
        };
        stack.push(ops.len());
        ops.push(Instruction { op, inputs });
    }
    if stack.len() != 1 || ops.last()?.op != Op::Block {
        return None;
    }
    Some(Body {
        params: &rows[..count],
        ops,
        rows: &rows[count..],
    })
}

impl<'a> Body<'a> {
    // The compiler can fold constants, discard branches or fuse stores.
    // Recover exact source coordinates only for a complete, ordered match.
    fn link(&self, sub: Expr<'a>, body: Expr<'a>) -> Option<Program<'a>> {
        let mut linked = Program::default();
        let params = index::params(sub);
        if params.len() != self.params.len() {
            return None;
        }
        for (p, row) in params.iter().zip(self.params) {
            let var = p.child("scalar")?;
            if p.kind() != "mandatory_parameter" || var.text() != row.value.as_deref()? {
                return None;
            }
            linked.pads.insert(var.id(), row.slot?);
        }
        let mut sites = vec![body; self.ops.len()];

        for (i, inst) in self.ops.iter().enumerate().rev() {
            let site = sites[i];
            let src = super::source::lower(site);
            if src.op != inst.op || src.inputs.len() != inst.inputs.len() {
                return None;
            }
            if matches!(inst.op, Op::Read(_)) {
                linked.pads.insert(site.id(), self.rows[i].slot?);
            }
            if inst.op == Op::Declare {
                let row = &self.rows[i];
                let var = site.field("variable")?;
                if var.text() != row.value.as_deref()?
                    || site.text().split_whitespace().next()? != "my"
                {
                    return None;
                }
                linked.pads.insert(var.id(), row.slot?);
                let attr = match site.field("attributes") {
                    Some(attrs) => match attrs.children().as_slice() {
                        [a] => Some(a.text()),
                        _ => return None,
                    },
                    None => None,
                };
                if attr != row.attribute.as_deref() {
                    return None;
                }
            }
            for (&index, &origin) in inst.inputs.iter().zip(&src.inputs) {
                sites[index] = origin;
            }

            linked.code.insert(
                site.id(),
                Inst {
                    op: inst.op,
                    inputs: src.inputs,
                },
            );
        }
        Some(linked)
    }
}

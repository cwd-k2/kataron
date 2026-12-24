//! Project the final report onto one complete straight-line CV. An operand
//! must point back to a declaration that this CV has already introduced.
use super::{
    Local,
    ops::{self, Operand},
};
use crate::{
    Report, Span,
    index::{self, Function},
    ir::{Op, Program},
    syntax::Expr,
    types::{Ty, Verdict},
};
use std::collections::{BTreeMap, HashMap, HashSet};

pub(super) struct Facts<'a> {
    program: &'a Program<'a>,
    types: HashMap<&'a Span, &'a Ty>,
    definitions: HashMap<&'a Span, usize>,
    storage: &'a BTreeMap<usize, Ty>,
}

impl<'a> Facts<'a> {
    pub fn new(report: &'a Report, file: &str, program: &'a Program<'a>) -> Self {
        Self {
            program,
            types: report.expressions.iter().map(|(s, t)| (s, t)).collect(),
            definitions: report
                .symbols
                .iter()
                .filter(|s| !s.declaration && s.def.file == file && s.name.starts_with('$'))
                .map(|s| (&s.span, s.def.span.start))
                .collect(),
            storage: &report.storage,
        }
    }

    pub fn encode(&self, f: &Function, sub: Expr<'_>) -> Option<(String, Vec<Local>)> {
        let sig = &f.sig;
        let contract = std::iter::once(&sig.ret).chain(&sig.args);
        if sub.header().is_some()
            || !f.annotated
            || f.minimum != sig.args.len()
            || !sig.requires.is_empty()
            || !contract.clone().all(primitive)
        {
            return None;
        }
        let block = sub.field("body")?;
        let ir = self.program.instruction(block);
        let body = &ir.inputs;
        if body.len() != block.children().len() {
            return None;
        }
        let (tail, stores) = body.split_last()?;
        let tail_op = self.program.instruction(*tail);
        let result = if tail_op.op == Op::Return {
            *tail_op.inputs.first()?
        } else {
            *tail
        };
        // XS checks standalone constants at CV construction time.
        if stores.is_empty() && (sig.args.is_empty() || result.kind() == "number") {
            return None;
        }
        let mut cv = Witness {
            facts: self,
            operands: HashMap::new(),
            names: HashSet::new(),
            pads: Vec::new(),
            shape: contract
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(" ")
                + " : ",
        };
        for (i, param) in index::params(sub).iter().enumerate() {
            cv.bind(param.child("scalar")?, Operand::Parameter(i))?;
        }
        for stmt in stores {
            cv.store(*stmt)?;
        }
        cv.emit(result, Some(&sig.ret))?;
        Some((cv.shape, cv.pads))
    }
}

fn primitive(t: &Ty) -> bool {
    matches!(t, Ty::Int | Ty::Num | Ty::Str | Ty::Bool)
}

struct Witness<'a, 's> {
    facts: &'a Facts<'a>,
    operands: HashMap<usize, Operand>,
    names: HashSet<&'s str>,
    pads: Vec<Local>,
    shape: String,
}

impl<'a: 's, 's> Witness<'a, 's> {
    fn bind(&mut self, var: Expr<'s>, operand: Operand) -> Option<()> {
        // Reject shadowing in this subset. Names never select an operand.
        if var.kind() != "scalar" || !self.names.insert(var.text()) {
            return None;
        }
        self.operands.insert(var.span().start, operand);
        Some(())
    }

    fn emit(&mut self, expr: Expr<'_>, bound: Option<&Ty>) -> Option<&'a Ty> {
        let actual = *self.facts.types.get(&expr.span())?;
        let target = bound.unwrap_or(actual);
        if !primitive(actual) || !primitive(target) || target.accepts(actual) != Verdict::Ok {
            return None;
        }
        let ops = ops::encode(self.facts.program, expr, target, |e| {
            let def = self.facts.definitions.get(&e.span())?;
            self.operands.get(def).copied()
        })?;
        self.shape.push_str(&ops);
        Some(actual)
    }

    fn store(&mut self, assign: Expr<'s>) -> Option<()> {
        let program = self.facts.program;
        let ir = program.instruction(assign);
        let (Op::Assign("="), &[lhs, rhs]) = (ir.op, ir.inputs.as_slice()) else {
            return None;
        };
        match program.instruction(lhs).op {
            Op::Declare if lhs.text().split_whitespace().next()? == "my" => self.declare(lhs, rhs),
            Op::Read(_) => {
                let start = self.facts.definitions.get(&lhs.span())?;
                let dest @ Operand::Local(_) = *self.operands.get(start)? else {
                    return None;
                };
                self.stored_value(rhs, Some(self.facts.storage.get(start)?))?;
                self.shape.push_str(&format!(" set {dest} ; "));
                Some(())
            }
            _ => None,
        }
    }

    fn stored_value(&mut self, rhs: Expr<'_>, bound: Option<&Ty>) -> Option<&'a Ty> {
        let actual = self.emit(rhs, bound)?;
        // Num arithmetic may promote even if flow analysis predicts Int.
        // The source storage bound must fit a copy as well.
        if let Some(source) = self
            .facts
            .definitions
            .get(&rhs.span())
            .and_then(|d| self.facts.storage.get(d))
        {
            if bound.unwrap_or(actual).accepts(source) != Verdict::Ok {
                return None;
            }
        }
        Some(actual)
    }

    fn declare(&mut self, lhs: Expr<'s>, rhs: Expr<'s>) -> Option<()> {
        let var = lhs.field("variable")?;
        if !var.text().is_ascii() {
            return None;
        }
        let start = var.span().start;
        let declared = self.facts.storage.get(&start);
        let attr = match (lhs.field("attributes"), declared) {
            (None, None) => "-".into(),
            (Some(attrs), Some(ty)) => {
                // The checker owns type resolution. Only the exact attribute
                // spelling is eligible for bypass, with no additional hooks.
                let attrs = attrs.children();
                let [a] = attrs.as_slice() else { return None };
                let expected = format!("T({ty})");
                if a.text() != expected {
                    return None;
                }
                expected
            }
            _ => return None,
        };
        let actual = self.stored_value(rhs, declared)?;
        self.bind(var, Operand::Local(self.pads.len()))?;
        self.shape
            .push_str(&format!(" my {} {attr} ; ", var.text()));
        self.pads.push(Local {
            name: var.text().into(),
            start,
            inferred: actual.to_string(),
            declared: declared.map(ToString::to_string),
        });
        Some(())
    }
}

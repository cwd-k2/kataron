//! Must analysis of normal construction exits. Types belong to the expression
//! checker. Presence and receiver identity are independent data-flow facts.
mod assignment;
mod loops;
use super::*;
use crate::ir::Op;
use std::collections::BTreeSet;

type NamesSet<'a> = BTreeSet<&'a str>;

#[derive(Clone, Default, PartialEq)]
struct State<'a> {
    fields: NamesSet<'a>,
    // Keep an outer reassignment even when a later declaration shadows it.
    bindings: BTreeMap<&'a str, Vec<Identity<'a>>>,
}
#[derive(Clone, Copy, PartialEq)]
enum Identity<'a> {
    SlotRef(&'a str),
    Receiver,
    Field(&'a str),
    Other,
    Maybe,
}

impl<'a> State<'a> {
    fn identity(&self, name: &str) -> Identity<'a> {
        self.bindings
            .get(name)
            .and_then(|v| v.last())
            .copied()
            .unwrap_or(Identity::Other)
    }
    fn bind(&mut self, name: &'a str, id: Identity<'a>) {
        self.bindings.entry(name).or_default().push(id);
    }
    fn current(&mut self, name: &str) -> Option<&mut Identity<'a>> {
        self.bindings.get_mut(name)?.last_mut()
    }
    fn meet(&mut self, other: &Self) {
        self.fields.retain(|k| other.fields.contains(k));
        for (name, stack) in &mut self.bindings {
            for (i, id) in stack.iter_mut().enumerate() {
                if other.bindings.get(name).and_then(|v| v.get(i)) != Some(id) {
                    *id = Identity::Maybe;
                }
            }
        }
    }
    fn leave(&mut self, outer: &Self) {
        self.bindings.retain(|name, stack| {
            let Some(saved) = outer.bindings.get(name) else {
                return false;
            };
            stack.truncate(saved.len());
            true
        });
    }
    fn slot(&self, lhs: Expr<'a>) -> Option<&'a str> {
        match lhs.kind() {
            "scalar" => match self.identity(lhs.text()) {
                Identity::Field(key) => Some(key),
                _ => None,
            },
            "hash_element_expression"
                if lhs.first()?.kind() == "scalar"
                    && self.identity(lhs.first()?.text()) == Identity::Receiver =>
            {
                lhs.field("key").and_then(extension::literal)
            }
            _ => None,
        }
    }
    fn invalidate(&mut self, n: Expr<'a>) {
        if let Some(key) = self.slot(n) {
            self.fields.remove(key);
        } else if let Identity::SlotRef(key) = self.identity(n.text()) {
            self.fields.remove(key);
        } else if matches!(
            self.identity(n.text()),
            Identity::Receiver | Identity::Maybe
        ) {
            self.fields.clear();
            if let Some(pair) = self.current(n.text()) {
                *pair = Identity::Maybe;
            }
        } else {
            for child in n.children() {
                self.invalidate(child);
            }
        }
    }
}

fn merge<'a>(a: Option<State<'a>>, b: Option<State<'a>>) -> Option<State<'a>> {
    match (a, b) {
        (Some(mut a), Some(b)) => {
            a.meet(&b);
            Some(a)
        }
        (a, b) => a.or(b),
    }
}

#[derive(Default)]
struct Flow<'a> {
    receiver_site: Option<usize>,
    returns: Option<State<'a>>,
    loops: Vec<loops::Transfers<'a>>,
}

impl<'a> Flow<'a> {
    fn sequence(&mut self, n: Expr<'a>, mut state: State<'a>) -> Option<State<'a>> {
        let outer = state.clone();
        for stmt in crate::ir::source_instruction(n).inputs {
            state = self.step(stmt, state)?;
        }
        state.leave(&outer);
        Some(state)
    }

    fn step(&mut self, n: Expr<'a>, mut s: State<'a>) -> Option<State<'a>> {
        if n.kind() == "statement_label" {
            if let Some(stmt) = n.children().last() {
                return self.step(*stmt, s);
            }
            return Some(s);
        }
        if let Some(plan) = crate::ir::Iteration::read(n) {
            return self.iterate(plan, s);
        }
        if n.kind() == "block" {
            return self.sequence(n, s);
        }
        let inst = crate::ir::source_instruction(n);
        let args = inst.inputs.as_slice();
        match (inst.op, args) {
            (Op::Undef, _) => {
                for child in n.children() {
                    s.invalidate(child);
                }
            }
            (Op::Branch { .. } | Op::Select, [test, yes, rest @ ..]) => {
                let outer = s.clone();
                s = self.step(*test, s)?;
                let a = self.step(*yes, s.clone());
                let b = match rest {
                    [no] => self.step(*no, s),
                    _ => Some(s),
                };
                s = merge(a, b)?;
                s.leave(&outer);
            }
            (Op::Return, _) => {
                for &arg in args {
                    s = self.step(arg, s)?;
                }
                self.returns = merge(self.returns.take(), Some(s));
                return None;
            }
            (Op::Call(name) | Op::Builtin(name), _) if diverges(name) => return None,
            (Op::Assign("="), [target, rhs]) => return self.assign(*target, *rhs, s),
            (Op::Declare, _) => self.declare(n, Identity::Other, &mut s),
            (Op::Binary("and" | "or" | "&&" | "||" | "//"), [a, b]) => {
                s = self.step(*a, s)?;
                return merge(Some(s.clone()), self.step(*b, s));
            }
            (op, _)
                if matches!(op, Op::Builtin("undef") | Op::Call(_) | Op::Assign(_))
                    || matches!(op.evaluation(), Some(crate::stdlib::Evaluation::Delete(_))) =>
            {
                for &arg in args {
                    s.invalidate(arg);
                }
            }
            (Op::Source, _) => match n.kind() {
                "function" if diverges(n.text()) => return None,
                "loopex_expression" => {
                    self.jump(n, s);
                    return None;
                }
                "do_expression" if !n.text().starts_with("try") && n.child("block").is_some() => {
                    return self.step(n.child("block").unwrap(), s);
                }
                "parenthesized_expression" | "expression_statement" => {
                    for child in n.children() {
                        s = self.step(child, s)?;
                    }
                }
                "hash_element_expression" | "comment" | "subroutine_declaration_statement" => (),
                "goto_expression" => {
                    self.returns = Some(State::default());
                    return None;
                }
                _ => s.invalidate(n),
            },
            _ => {
                for &arg in args {
                    s = self.step(arg, s)?;
                }
            }
        }
        Some(s)
    }
}

pub(super) fn analyze<'a>(
    statements: &[(&'a str, Expr<'a>)],
    attrs: &BTreeMap<usize, Attribute<'a>>,
    layouts: &Layouts,
    hooks: &BTreeMap<usize, Hook<'a>>,
) -> BTreeMap<&'a str, NamesSet<'a>> {
    let mut present = BTreeMap::<&str, NamesSet>::new();
    let mut declared = BTreeMap::<&str, NamesSet>::new();
    for &(pkg, stmt) in statements {
        if let Some(call) = stmt.first()
            && let Some(attr) = attrs.get(&call.span().start)
        {
            declared.entry(pkg).or_default().insert(attr.name());
            let fields = present.entry(pkg).or_default();
            if attr.seeded() {
                fields.insert(attr.name());
            }
        }
    }
    let mut visible = BTreeMap::<&str, NamesSet>::new();
    for &(pkg, stmt) in statements {
        let Some(fields) = present.get_mut(pkg) else {
            continue;
        };
        let mut flow = Flow::default();
        let mut input = State::default();
        let body = if layouts.is_native(pkg) {
            let scope = visible.entry(pkg).or_default();
            if let Some(field) = stmt.first().and_then(Expr::native_field) {
                scope.insert(field.text());
            }
            if stmt.kind() != "class_phaser_statement" {
                continue;
            }
            for &name in scope.iter() {
                if let Some(key) = name.strip_prefix('$') {
                    input.bind(name, Identity::Field(key));
                }
            }
            stmt.child("block")
        } else if let Some(hook) = hooks.get(&stmt.id()) {
            if let Some(param) = hook.receiver {
                if stmt.child("signature").is_some() {
                    input.bind(param.text(), Identity::Receiver);
                } else {
                    flow.receiver_site = Some(param.id());
                }
            }
            stmt.field("body")
        } else {
            continue;
        };
        let Some(body) = body else { continue };
        input.fields = std::mem::take(fields);
        let tail = flow.step(body, input);
        *fields = merge(tail, flow.returns).map_or_else(|| declared[pkg].clone(), |s| s.fields);
    }
    present
}

fn diverges(name: &str) -> bool {
    crate::stdlib::candidate(name).is_some_and(|b| {
        b.sig.ret == crate::types::Ty::Never && (!b.plan.core_only || name.starts_with("CORE::"))
    })
}

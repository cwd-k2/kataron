//! Must analysis of normal construction exits. Types belong to the expression
//! checker. Presence and receiver identity are independent data-flow facts.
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
    Field,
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
            "scalar" if self.identity(lhs.text()) == Identity::Field => {
                lhs.text().strip_prefix('$')
            }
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
    loops: Vec<Option<State<'a>>>,
}

impl<'a> Flow<'a> {
    fn step(&mut self, n: Expr<'a>, mut s: State<'a>) -> Option<State<'a>> {
        let inst = crate::ir::source_instruction(n);
        let args = inst.inputs.as_slice();
        match (inst.op, args) {
            (Op::Undef, _) => {
                for child in n.children() {
                    s.invalidate(child);
                }
            }
            (Op::Block, _) => {
                let outer = s.clone();
                for &stmt in args {
                    s = self.step(stmt, s)?;
                }
                s.leave(&outer);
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
            (Op::Call("die" | "exit") | Op::Builtin("die" | "exit"), _) => return None,
            (Op::Assign("="), [target, rhs]) => {
                s = self.step(*rhs, s)?;
                let id = if rhs.kind() == "refgen_expression" {
                    rhs.first()
                        .and_then(|v| s.slot(v))
                        .map_or(Identity::Other, Identity::SlotRef)
                } else {
                    match s.identity(rhs.text()) {
                        Identity::Field => Identity::Other,
                        other => other,
                    }
                };
                if target.kind() == "variable_declaration" {
                    self.declare(*target, id, &mut s);
                } else if let Some(key) = s.slot(*target) {
                    s.fields.insert(key);
                } else if let Some(pair) = s.current(target.text()) {
                    *pair = id;
                } else if target.kind() != "scalar" || target.text().starts_with("$$") {
                    s.invalidate(*target);
                }
            }
            (Op::Declare, _) => self.declare(n, Identity::Other, &mut s),
            (Op::Binary("and" | "or" | "&&" | "||" | "//"), [a, b]) => {
                s = self.step(*a, s)?;
                return merge(Some(s.clone()), self.step(*b, s));
            }
            (Op::Builtin("delete" | "undef") | Op::Call(_) | Op::Assign(_), _) => {
                for &arg in args {
                    s.invalidate(arg);
                }
            }
            (Op::Source, _) => match n.kind() {
                "function" if matches!(n.text(), "die" | "exit") => return None,
                "loopex_expression" if !self.loops.is_empty() => {
                    let exits = self.loops.last_mut().unwrap();
                    *exits = merge(exits.take(), Some(s));
                    return None;
                }
                "loop_statement"
                | "for_statement"
                | "cstyle_for_statement"
                | "postfix_loop_expression"
                | "postfix_for_expression" => return self.iterate(n, s),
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

    fn declare(&self, lhs: Expr<'a>, value: Identity<'a>, state: &mut State<'a>) {
        // All slots shadow outer names. A scalar assignment can copy
        // identity directly, a destructuring assignment needs a known slot.
        let single = lhs.field("variable").is_some();
        for var in lhs.children().into_iter().filter(|v| v.kind() == "scalar") {
            let id = if self.receiver_site == Some(var.id()) {
                Identity::Receiver
            } else if single {
                value
            } else {
                Identity::Other
            };
            state.bind(var.text(), id);
        }
    }

    fn iterate(&mut self, n: Expr<'a>, mut head: State<'a>) -> Option<State<'a>> {
        let Some(body) = n.field("block").or_else(|| n.first()) else {
            return Some(head);
        };
        for child in n.children() {
            if child.id() != body.id() {
                head.invalidate(child);
            }
        }
        // Descending chain: a field can disappear once and a binding can
        // become uncertain once. Include zero trips and conservatively treat
        // loop transfers as both possible exits and back edges.
        loop {
            self.loops.push(None);
            let tail = self.step(body, head.clone());
            let Some(mut back) = merge(tail, self.loops.pop().unwrap()) else {
                break;
            };
            back.leave(&head);
            back.meet(&head);
            if back == head {
                break;
            }
            head = back;
        }
        Some(head)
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
                input.bind(name, Identity::Field);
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

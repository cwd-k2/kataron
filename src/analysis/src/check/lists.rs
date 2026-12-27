//! Perl list context. A list of slots flattens at its use site, an
//! array reference occupies exactly one slot. Do not repeat evaluation.
use super::*;
use crate::stdlib::environment::{Iteration, iteration};

// A variable-length spread makes positional claims about the whole
// result unsafe. An array reference in scalar position stays one slot.
pub(super) struct ListBuilder {
    slots: Vec<Ty>,
    spread: Ty,
}

impl ListBuilder {
    pub(super) fn new() -> Self {
        Self {
            slots: vec![],
            spread: Never,
        }
    }

    pub(super) fn add(&mut self, ty: Ty, expands: bool) -> Ty {
        match ty {
            Tuple(xs) => {
                let elem = xs.iter().cloned().fold(Never, Ty::join);
                self.slots.extend(xs);
                elem
            }
            Array(t) if expands => {
                self.spread = std::mem::replace(&mut self.spread, Never).join(*t.clone());
                *t
            }
            Unknown if expands => {
                self.spread = Unknown;
                Unknown
            }
            t => {
                self.slots.push(t.clone());
                t
            }
        }
    }
    pub(super) fn finish(self) -> Ty {
        if self.spread == Never {
            Tuple(self.slots)
        } else {
            self.slots.into_iter().fold(self.spread, Ty::join).array()
        }
    }
}

pub(super) fn scalar_projection(t: Ty) -> Ty {
    match t {
        Context(s, _) => scalar_projection(*s),
        Union(ref arms) if !arms.iter().any(|t| matches!(t, Tuple(_) | Context(..))) => t,
        // A fallible Perl list producer may also return an empty result.
        // Project each successful list before joining the failure path.
        Union(arms) if arms.iter().any(|t| matches!(t, Undef | Context(..))) => arms
            .into_iter()
            .map(|t| match t {
                Tuple(mut xs) => xs.pop().unwrap_or(Undef),
                other => scalar_projection(other),
            })
            .fold(Never, Ty::join),
        Union(arms) => arms
            .into_iter()
            .map(scalar_projection)
            .fold(Never, Ty::join),
        t => t,
    }
}

// Raw expression results use Array for a reference. A variable-length
// list reaches a return edge as Context(_, Array), retaining expansion.
// Preserve this distinction before the two arms of wantarray are combined.
pub(super) fn return_list(t: Ty) -> Ty {
    match t {
        value @ Array(_) => Tuple(vec![value]),
        other => list_projection(other),
    }
}

// Join alternatives by slot in list context, preserving missing positions.
// An array reference is one value even if it contains multiple elements.
pub(super) fn list_projection(t: Ty) -> Ty {
    match t {
        Context(_, list) => list_projection(*list),
        Union(arms) if arms.iter().any(|v| matches!(v, Tuple(_) | Context(..))) => {
            if arms
                .iter()
                .any(|v| matches!(v,Context(_,xs) if matches!(xs.as_ref(),Array(_))))
            {
                return arms
                    .into_iter()
                    .map(|v| {
                        let list = matches!(v, Context(..));
                        match list_projection(v) {
                            Array(t) if list => *t,
                            Tuple(xs) => xs.into_iter().fold(Never, Ty::join),
                            other => other,
                        }
                    })
                    .fold(Never, Ty::join)
                    .array();
            }

            let rows: Vec<_> = arms
                .into_iter()
                .map(|arm| match list_projection(arm) {
                    Tuple(items) => items,
                    v => vec![v],
                })
                .collect();
            let width = rows.iter().map(Vec::len).max().unwrap_or(0);
            Tuple(
                (0..width)
                    .map(|i| {
                        rows.iter()
                            .map(|row| row.get(i).cloned().unwrap_or(Undef))
                            .fold(Never, Ty::join)
                    })
                    .collect(),
            )
        }
        t => t,
    }
}

// Merge already expanded alternatives. Padding a shorter list here
// would invent arguments and shift the suffix following the conditional.
pub(super) fn join_rows(left: Ty, right: Ty) -> Ty {
    fn elements(t: Ty) -> Ty {
        match t {
            Tuple(slots) => slots.into_iter().fold(Never, Ty::join),
            Array(elem) => *elem,
            t => t,
        }
    }
    match (left, right) {
        (Never, t) | (t, Never) => t,
        (Tuple(a), Tuple(b)) if a.len() == b.len() => {
            Tuple(a.into_iter().zip(b).map(|(x, y)| x.join(y)).collect())
        }
        (a, b) => elements(a).join(elements(b)).array(),
    }
}

// Preserve heterogeneous positions, bounded independently of the literal
// count. A dynamic or large repetition still has a known element type.
fn repeated_list(values: Ty, times: Option<usize>) -> Ty {
    match (values, times) {
        (Never, _) => Never,
        (_, Some(0)) => Tuple(vec![]),
        (Tuple(items), Some(n)) if items.len().saturating_mul(n) <= 256 => {
            let size = items.len() * n;
            Tuple(items.into_iter().cycle().take(size).collect())
        }
        (Tuple(items), _) => items.into_iter().fold(Never, Ty::join).array(),
        (array @ Array(_), _) => array,
        (other, _) => other.array(),
    }
}

pub(super) fn spread_node(n: Expr<'_>) -> bool {
    if n.kind() == "assignment_expression"
        && let Some(lhs) = n.field("left")
    {
        return lhs.field("variable").unwrap_or(lhs).kind() == "array";
    }
    matches!(n.kind(), "array" | "array_deref_expression")
        || iteration(n).is_some()
        || n.kind() == "binary_expression"
            && (matches!(n.get("operator"), ".." | "..." | "=~")
                || n.get("operator") == "x"
                    && n.field("left")
                        .is_some_and(|e| e.kind() == "parenthesized_expression"))
}

impl Check<'_> {
    pub(super) fn annotation(&mut self, n: Expr<'_>) -> Option<Ty> {
        let s = n.contract()?;
        let t =
            self.annotations
                .constrained(n.span().start)
                .and_then(|(t, goals)| {
                    for g in goals {
                        self.out.require(n.span(), &g, &self.given);
                    }
                    match (n.kind(), t) {
                        ("array", Storage(t)) if matches!(*t, Array(_)) => Ok(*t),
                        ("hash", Storage(t)) if matches!(*t, Hash(_)) => Ok(*t),
                        ("array" | "variable_declaration", t @ Tuple(_))
                        | ("hash", t @ Record(_)) => Ok(t),
                        ("scalar", t) if !matches!(t, Storage(_) | Void | Tuple(_)) => Ok(t),
                        _ => Err(format!("invalid {s} contract for {}", n.kind())),
                    }
                });
        t.map_err(|e| self.out.emit(n.span(), "InvalidType", e))
            .ok()
    }
    pub(super) fn scalar(&mut self, n: Expr<'_>) -> Ty {
        let ty = self.expr(n);
        // A list assignment in a condition yields the RHS count, including
        // when the LHS is a destructuring declaration.
        let mut inner = n;
        while inner.kind() == "parenthesized_expression" {
            let Some(child) = inner.first() else {
                break;
            };
            inner = child;
        }
        if ty != Never
            && inner.kind() == "assignment_expression"
            && inner.field("left").is_some_and(|l| match l.kind() {
                "array"
                | "hash"
                | "parenthesized_expression"
                | "list_expression"
                | "stub_expression" => true,
                "variable_declaration" => l
                    .field("variable")
                    .is_none_or(|v| matches!(v.kind(), "array" | "hash")),
                _ => false,
            })
        {
            return Int;
        }
        let ty = scalar_projection(ty);
        if (matches!(
            inner.kind(),
            "anonymous_slice_expression" | "slice_expression"
        ) || (inner.kind() == "do_expression"
            && inner
                .child("block")
                .and_then(|b| b.children().last().copied())
                .and_then(Expr::first)
                .is_some_and(|e| e.kind() == "anonymous_slice_expression")))
            && let Tuple(values) = ty
        {
            return values.into_iter().last().unwrap_or(Undef);
        }
        if let Tuple(items) = &ty {
            if items.is_empty() && inner.kind() == "stub_expression" {
                return Undef;
            }

            self.out.emit(
                n.span(),
                "ResultCount",
                "list result in scalar context; select a slot or capture with [...]",
            );
            Unknown
        } else {
            ty
        }
    }
    pub(super) fn array_initializer(&mut self, n: Expr<'_>, expected: Option<&Ty>) -> Ty {
        match (self.sequence(n.list()), expected) {
            (Tuple(xs), Some(Array(t))) if xs.is_empty() => t.clone().array(),
            (Tuple(xs), Some(Array(_))) => xs.into_iter().fold(Never, Ty::join).array(),
            (t, _) => t,
        }
    }
    pub(super) fn list_arm(&mut self, n: Expr<'_>) -> Ty {
        let (ty, expands) = self.list_item(n);
        if expands { ty } else { return_list(ty) }
    }
    pub(super) fn list_value(&mut self, n: Expr<'_>) -> Ty {
        self.list_item(n).0
    }
    pub(super) fn list_item(&mut self, n: Expr<'_>) -> (Ty, bool) {
        let t = match n.kind() {
            "conditional_expression" => {
                return (list_projection(self.list_branch(n)), true);
            }
            "array" | "array_deref_expression" => match self.array_type(n) {
                TupleRef(xs) => Tuple(xs),
                t @ (Tuple(_) | Array(_) | Never | Unknown) => t,
                // An unverified dereference is not a one-element list
                // containing the operand. Its arity is also unknown.
                t if aggregate_base(n).id() != n.id() => {
                    self.out.emit(
                        n.span(),
                        "Unchecked",
                        format!("cannot establish array reference from {t}"),
                    );
                    Unknown
                }
                t => t,
            },
            "slice_expression" => return (self.slice(n), true),
            _ if iteration(n).is_some() => return (self.iteration_value(n, false), true),
            "parenthesized_expression" | "list_expression" => {
                return (self.sequence(n.list()), true);
            }
            "match_regexp" | "binary_expression"
                if n.kind() == "match_regexp"
                    || n.get("operator") == "=~"
                        && n.field("right").is_some_and(|v| v.kind() == "match_regexp") =>
            {
                self.expr(n);
                // A failed match has no slots. Capture count and optional
                // groups depend on the regex and cannot be read as a Bool.
                if let Some(groups) = captures::groups(n) {
                    return (Tuple(vec![Str.nullable(); groups.len()]), true);
                }
                return (Unknown.array(), true);
            }
            "binary_expression" if matches!(n.get("operator"), ".." | "...") => {
                let a = n.field("left").map_or(Unknown, |x| self.scalar(x));
                let b = n.field("right").map_or(Unknown, |x| self.scalar(x));
                if a == Str && b == Str {
                    string_range(n).array()
                } else {
                    Int.array()
                }
            }
            "binary_expression" if n.get("operator") == "x" && spread_node(n) => {
                let values = n
                    .field("left")
                    .map_or(Never, |left| self.sequence(left.list()));
                let times = n.field("right").and_then(|count| {
                    self.scalar(count);
                    // Leading zeroes can denote octal literals.
                    let raw = count.text();
                    (raw == "0" || !raw.starts_with('0'))
                        .then(|| raw.parse::<usize>().ok())
                        .flatten()
                });
                repeated_list(values, times)
            }
            _ => self.expr(n),
        };
        let expands = spread_node(n)
            || matches!(&t,Union(arms) if arms.iter().any(|t|matches!(t,Context(..))))
            || matches!(t, Context(..));
        (list_projection(t), expands)
    }
    pub(super) fn iteration_value(&mut self, n: Expr<'_>, scalar_context: bool) -> Ty {
        match iteration(n) {
            Some(Iteration::Topic { outputs, scalar }) => {
                let list = self.topic_list(n, *outputs);
                if scalar_context { scalar.clone() } else { list }
            }
            Some(Iteration::Permutation(keys)) => self.permutation(n, keys),
            None => Unknown,
        }
    }
    fn permutation(&mut self, n: Expr<'_>, keys: &[&str]) -> Ty {
        let elem = self.elements(n.field("list"));
        if let Some(cb) = n.field("callback") {
            if cb.kind() == "block" {
                let relation = n
                    .field("list")
                    .map_or(Relation::None, |v| self.iterator_relation(v));
                let mut saved = vec![];
                for &name in keys {
                    let key = Binding::Named(name.into());
                    let mut slot = Slot::implicit(elem.clone());
                    slot.relation = relation;
                    if !self.env.contains_key(&key) {
                        self.env.insert(key.clone(), slot);
                        saved.push(key);
                    }
                }
                self.scoped_block(n, cb, false);
                for key in saved {
                    self.env.remove(&key);
                }
            } else {
                self.expr(cb);
            }
        }
        elem.array()
    }
    pub(super) fn list_slice(&mut self, n: Expr<'_>) -> Ty {
        let Some(list) = n.field("list") else {
            return Unknown;
        };
        let src = self.sequence(list.list());
        let Some(keys) = n
            .children()
            .into_iter()
            .last()
            .filter(|i| i.id() != list.id())
        else {
            return Unknown;
        };
        Tuple(
            keys.list()
                .into_iter()
                .map(|i| {
                    self.scalar(i);
                    match &src {
                        Tuple(items) => i
                            .text()
                            .parse::<usize>()
                            .map_or(Unknown, |j| items.get(j).cloned().unwrap_or(Undef)),
                        Array(t) => t.as_ref().clone().nullable(),
                        _ => Unknown,
                    }
                })
                .collect(),
        )
    }
    pub(super) fn elements(&mut self, n: Option<Expr<'_>>) -> Ty {
        let Some(n) = n else { return Never };
        self.sequence_element(n.list())
    }
    pub(super) fn sequence_element(&mut self, nodes: Vec<Expr<'_>>) -> Ty {
        match self.sequence(nodes) {
            Tuple(xs) => xs.into_iter().fold(Never, Ty::join),
            Array(t) => *t,
            t => t,
        }
    }
    pub(super) fn sequence(&mut self, nodes: Vec<Expr<'_>>) -> Ty {
        self.sequence_value(nodes, false)
    }

    // The same single evaluation serves list consumers and return sites.
    // Only a return site needs the separate scalar result of a variable list.
    fn sequence_value(&mut self, nodes: Vec<Expr<'_>>, returning: bool) -> Ty {
        let nodes = self.expand_unary_tail(&nodes).unwrap_or(nodes);
        let last = nodes.last().filter(|_| returning).map(|n| n.id());
        let mut scalar = Unknown;
        let mut items = ListBuilder::new();
        let single = nodes.len() == 1;
        for n in nodes {
            let (ty, expansion) = self.list_item(n);
            if ty == Never {
                return Never;
            }
            if Some(n.id()) == last {
                scalar = match n.kind() {
                    "array" | "array_deref_expression" => Int,
                    _ if !expansion && !matches!(ty, Tuple(_)) => ty.clone(),
                    _ => Unknown,
                };
            }
            let expands =
                expansion || single && n.kind().ends_with("_call_expression") && ty == Unknown;
            let elem = items.add(ty, expands);
            self.array_items.insert(n.id(), elem);
        }
        let result = items.finish();
        if returning && matches!(result, Array(_)) {
            builtins::contexts(scalar, result)
        } else {
            result
        }
    }
    pub(super) fn capture(&mut self, n: Expr<'_>, fixed: bool) -> Ty {
        let nodes = n.first().map_or_else(Vec::new, Expr::list);
        let single = nodes.len() == 1;
        match self.sequence(nodes) {
            Tuple(xs) if fixed || single && xs.len() > 1 => TupleRef(xs),
            Tuple(xs) => xs.into_iter().fold(Never, Ty::join).array(),
            t => t,
        }
    }
    // Several tuple alternatives all require positional capture. Two
    // different callback signatures cannot supply one set of inputs.
    pub(super) fn literal_context<'a>(n: Expr<'_>, expected: &'a Ty) -> Option<&'a Ty> {
        let Union(arms) = expected else {
            return Some(expected);
        };
        match n.kind() {
            "anonymous_array_expression" if !arms.iter().any(|v| matches!(v, Array(_))) => {
                arms.iter().find(|v| matches!(v, TupleRef(_)))
            }
            "anonymous_subroutine_expression" => {
                let mut functions = arms.iter().filter(|v| matches!(v, Fn(_)));
                let first = functions.next()?;
                functions.next().is_none().then_some(first)
            }
            _ => None,
        }
    }

    // Expected types direct evaluation only. The enclosing assignment,
    // argument or exit checks the actual value against the whole contract.
    pub(super) fn contextual_literal(&mut self, n: Expr<'_>, expected: &Ty) -> Option<Ty> {
        let expected = Self::literal_context(n, expected)?;
        match (n.kind(), expected) {
            ("anonymous_array_expression", TupleRef(_)) => Some(self.capture(n, true)),
            ("anonymous_subroutine_expression", Fn(sig)) => {
                Some(self.closure_in_context(n, &sig.args, Some(&sig.ret)))
            }
            _ => None,
        }
    }
    pub(super) fn result(&mut self, n: Expr<'_>) -> Ty {
        if matches!(
            n.kind(),
            "anonymous_array_expression" | "anonymous_subroutine_expression"
        ) && let Some(expected) = self
            .body
            .result
            .expected
            .as_ref()
            .or(self.body.result.literal_hint.as_ref())
            .cloned()
            && let Some(value) = self.contextual_literal(n, &expected)
        {
            return value;
        }
        if n.kind() == "stub_expression" && n.text() == "()" && self.body.result.expected.is_none()
        {
            return builtins::contexts(Undef, Tuple(vec![]));
        }
        if matches!(n.kind(), "array" | "array_deref_expression")
            && self.body.result.expected.is_none()
        {
            let list = self.list_value(n);
            return builtins::contexts(Int, list);
        }
        if n.kind() == "anonymous_slice_expression" {
            let slots = self.list_slice(n);
            let scalar = if let Tuple(xs) = &slots {
                xs.last().cloned().unwrap_or(Undef)
            } else {
                Unknown
            };
            return builtins::contexts(scalar, slots);
        }
        if matches!(n.kind(), "list_expression" | "parenthesized_expression") && n.list().len() != 1
        {
            self.sequence_value(n.list(), self.body.result.expected.is_none())
        } else if matches!(
            n.kind(),
            "array" | "array_deref_expression" | "slice_expression"
        ) || matches!(iteration(n), Some(Iteration::Topic { .. }))
        {
            match self.list_value(n) {
                Tuple(ts) => Tuple(ts),
                _ => Unknown,
            }
        } else {
            self.expr(n)
        }
    }
    fn topic_list(&mut self, n: Expr<'_>, outputs: bool) -> Ty {
        let (Some(input), Some(cb)) = (n.field("list"), n.field("callback")) else {
            return Unknown;
        };
        let (element, t) = self.with_topic(cb, &input.list(), |checker| {
            if !outputs {
                return checker.expr(cb);
            }
            if cb.kind() != "block" {
                return checker.elements(Some(cb));
            }
            let Some((prefix, output)) = map_block(cb) else {
                return Never;
            };
            let saved = checker.env.clone();
            for stmt in prefix {
                checker.expr(stmt);
            }
            let result = checker.elements(Some(output));
            checker.restore_locals(saved);
            result
        });
        if outputs { t.array() } else { element.array() }
    }
}

// A map block emits only the final expression, in list context.
fn map_block(callback: Expr<'_>) -> Option<(Vec<Expr<'_>>, Expr<'_>)> {
    let mut statements = callback.children();
    let last = statements.pop()?;
    let value = if last.kind() == "expression_statement" {
        last.first().unwrap_or(last)
    } else {
        last
    };
    Some((statements, value))
}

pub(super) fn map_result(n: Expr<'_>) -> Option<Expr<'_>> {
    if !matches!(iteration(n), Some(Iteration::Topic { outputs: true, .. })) {
        return None;
    }
    let callback = n.field("callback")?;
    Some(if callback.kind() == "block" {
        map_block(callback)?.1
    } else {
        callback
    })
}

// Match the lists evaluated in the callback. The per-expression cache
// keeps alternatives that would be lost when joined with an unknown item.
pub(super) fn map_outputs(n: Expr<'_>) -> Option<Vec<Expr<'_>>> {
    let output = map_result(n)?;
    if output.kind() == "conditional_expression" {
        let mut items = output.field("consequent")?.list();
        items.extend(output.field("alternative")?.list());
        Some(items)
    } else {
        Some(output.list())
    }
}

fn string_range(n: Expr<'_>) -> Ty {
    // Perl treats decimal strings as numbers unless the
    // starting string carries significant leading zeroes.
    let left = n.field("left").and_then(crate::extension::literal);
    let right = n.field("right").and_then(crate::extension::literal);
    let decimal = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    match (left, right) {
        (Some(x), Some(y)) if decimal(x) && decimal(y) => {
            if x.len() > 1 && x.starts_with('0') {
                Str
            } else {
                Int
            }
        }
        (Some(x), Some(y))
            if [x, y]
                .iter()
                .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphabetic())) =>
        {
            Str
        }
        _ => Int.join(Str),
    }
}

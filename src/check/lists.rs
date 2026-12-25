//! Perl list context. A list of slots flattens at its use site, an
//! array reference occupies exactly one slot. Do not repeat evaluation.
use super::*;

pub(super) fn scalar_projection(t: Ty) -> Ty {
    match t {
        Context(s, _) => scalar_projection(*s),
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

// Join alternatives by slot in list context, preserving missing positions.
// An array reference is one value even if it contains multiple elements.
fn list_projection(t: Ty) -> Ty {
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
    matches!(
        n.kind(),
        "array" | "array_deref_expression" | "map_grep_expression" | "sort_expression"
    ) || n.kind() == "binary_expression"
        && (matches!(n.get("operator"), ".." | "..." | "=~")
            || n.get("operator") == "x"
                && n.field("left")
                    .is_some_and(|e| e.kind() == "parenthesized_expression"))
}

impl Check<'_> {
    pub(super) fn annotation(&mut self, n: Expr<'_>) -> Option<Ty> {
        let s = n.contract()?;
        let t = crate::signature::contract::constrained(s, self.names, &self.params).and_then(
            |(t, goals)| {
                for g in goals {
                    self.out.require(n.span(), &g, &self.given);
                }
                match (n.kind(), t) {
                    ("array", Storage(t)) if matches!(*t, Array(_)) => Ok(*t),
                    ("hash", Storage(t)) if matches!(*t, Hash(_)) => Ok(*t),
                    ("array" | "variable_declaration", t @ Tuple(_)) | ("hash", t @ Record(_)) => {
                        Ok(t)
                    }
                    ("scalar", t) if !matches!(t, Storage(_) | Void | Tuple(_)) => Ok(t),
                    _ => Err(format!("invalid {s} contract for {}", n.kind())),
                }
            },
        );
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
        if inner.kind() == "anonymous_slice_expression"
            || (inner.kind() == "do_expression"
                && inner
                    .child("block")
                    .and_then(|b| b.children().last().copied())
                    .and_then(Expr::first)
                    .is_some_and(|e| e.kind() == "anonymous_slice_expression"))
        {
            if let Tuple(values) = ty {
                return values.into_iter().last().unwrap_or(Undef);
            }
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
    pub(super) fn list_value(&mut self, n: Expr<'_>) -> Ty {
        self.list_item(n).0
    }
    fn list_item(&mut self, n: Expr<'_>) -> (Ty, bool) {
        let t = match n.kind() {
            "array" | "array_deref_expression" => match self.array_type(n) {
                TupleRef(xs) => Tuple(xs),
                t => t,
            },
            "readline_expression" => {
                self.observe(n, "readline", &Effects::label("IO"));
                return (Str.array(), true);
            }
            "slice_expression" => return (self.slice(n), true),
            "map_grep_expression" => self.map_list(n),
            "sort_expression" => self.sorted(n),
            "parenthesized_expression" | "list_expression" => {
                return (self.sequence(n.list()), true);
            }
            "binary_expression"
                if n.get("operator") == "=~"
                    && n.field("right").is_some_and(|v| v.kind() == "match_regexp") =>
            {
                self.expr(n);
                // A failed match has no slots. Capture count and optional
                // groups depend on the regex and cannot be read as a Bool.
                if let Some(count) = captures::numeric(n) {
                    return (Tuple(vec![Str.nullable(); count]), true);
                }
                return (Unknown.array(), true);
            }
            "binary_expression" if matches!(n.get("operator"), ".." | "...") => {
                let a = n.field("left").map_or(Unknown, |x| self.scalar(x));
                let b = n.field("right").map_or(Unknown, |x| self.scalar(x));
                if a == Str && b == Str {
                    Str.array()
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
    pub(super) fn sorted(&mut self, n: Expr<'_>) -> Ty {
        let elem = self.elements(n.field("list"));
        if let Some(cb) = n.field("callback") {
            self.expr(cb);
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
        match self.sequence(n.list()) {
            Tuple(xs) => xs.into_iter().fold(Never, Ty::join),
            Array(t) => *t,
            t => t,
        }
    }
    pub(super) fn sequence(&mut self, nodes: Vec<Expr<'_>>) -> Ty {
        let mut slots = vec![];
        let mut spread = Never;
        let single = nodes.len() == 1;
        for n in nodes {
            let (ty, expansion) = self.list_item(n);
            if ty == Never {
                return Never;
            }
            let elem = match ty {
                Tuple(xs) => {
                    let elem = xs.iter().cloned().fold(Never, Ty::join);
                    slots.extend(xs);
                    elem
                }
                Array(t) if expansion => {
                    spread = spread.join(*t.clone());
                    *t
                }
                Unknown if expansion || single && n.kind().ends_with("_call_expression") => {
                    spread = Unknown;
                    Unknown
                }
                t => {
                    slots.push(t.clone());
                    t
                }
            };
            self.array_items.insert(n.span().start, elem);
        }
        if spread != Never {
            slots.into_iter().fold(spread, Ty::join).array()
        } else {
            Tuple(slots)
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
    pub(super) fn result(&mut self, n: Expr<'_>) -> Ty {
        if n.kind() == "stub_expression" && n.text() == "()" && self.body.expected.is_none() {
            return builtins::contexts(Undef, Tuple(vec![]));
        }
        if matches!(n.kind(), "array" | "array_deref_expression") && self.body.expected.is_none() {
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
            self.sequence(n.list())
        } else if matches!(
            n.kind(),
            "array" | "array_deref_expression" | "slice_expression" | "map_grep_expression"
        ) {
            match self.list_value(n) {
                Tuple(ts) => Tuple(ts),
                _ => Unknown,
            }
        } else {
            self.expr(n)
        }
    }
    pub(super) fn unpack(&mut self, l: Expr<'_>, r: Option<Expr<'_>>) -> Ty {
        let result = r.map_or_else(|| Tuple(vec![]), |n| self.sequence(n.list()));
        let group = self.annotation(l);
        if let (Some(expected), Some(src)) = (&group, r) {
            self.check_arg(src, expected, &result, "destructuring")
        }
        // The tuple annotation also bounds later writes to individual slots.
        let mut bounds = match group {
            Some(Tuple(ts)) => ts.into_iter(),
            _ => Vec::new().into_iter(),
        };
        let mut slots = match &result {
            Tuple(xs) => xs.clone().into_iter(),
            _ => vec![].into_iter(),
        };
        let mut extra = match &result {
            // A single unresolved producer can return more than one slot.
            Tuple(xs)
                if xs == &[Unknown]
                    && r.is_some_and(|src| {
                        src.list().iter().any(|n| {
                            n.kind().ends_with("_call_expression")
                                || n.kind() == "conditional_expression"
                        })
                    }) =>
            {
                Some(Unknown)
            }
            Tuple(_) if self.body.open_arguments && r.is_some_and(|src| src.text() == "@_") => {
                Some(Unknown)
            }
            Array(t) => Some(t.as_ref().clone().nullable()),
            Unknown => Some(Unknown),
            _ => None,
        };
        let declaration = l.kind() == "variable_declaration";
        let vars = if declaration {
            l.children()
        } else if l.kind() == "stub_expression" {
            vec![]
        } else {
            l.list()
        };
        let digits = r.and_then(captures::numeric).unwrap_or(0);
        for (i, site) in vars.into_iter().enumerate() {
            let var = site.field("variable").unwrap_or(site);
            let value = if var.kind() == "hash" {
                // A hash consumes every remaining key/value pair. An implicit
                // argument tuple describes only the known positional prefix.
                slots = Vec::new().into_iter();
                extra = None;
                Hash(Box::new(Unknown))
            } else if var.kind() == "array" {
                match extra.take() {
                    Some(t) => t.array(),
                    None => Tuple(slots.by_ref().collect()),
                }
            } else {
                slots.next().or_else(|| extra.clone()).unwrap_or(Undef)
            };
            let bound = if var.kind() == "array" && bounds.len() != 0 {
                Some(Tuple(bounds.by_ref().collect()))
            } else {
                bounds.next()
            };
            if var.kind() == "undef_expression" {
                continue;
            }
            if !declaration && site.kind() != "variable_declaration" {
                let binding = self.program.binding(var);
                let bound = self.binding_bound(&binding).cloned();
                if let Some(t) = &bound {
                    self.check_arg(var, t, &value, "list assignment");
                }
                let was_numeric = self.env.get(&binding).is_some_and(|s| s.numeric);
                self.forget(&binding);
                if let Some(slot) = self.env.get_mut(&binding) {
                    slot.numeric = i < digits
                        || was_numeric
                            && (matches!(value, Num | Int)
                                || r.and_then(|src| src.list().get(i).copied())
                                    .and_then(crate::extension::literal)
                                    == Some(""));
                    slot.current = value;
                    self.body.facts.invalidate(var.text());
                }
                continue;
            }
            let expected = self.annotation(var);
            if let Some(t) = &expected {
                self.check_arg(var, t, &value, "list slot")
            }
            let expected = expected.or(bound);
            let current = if value.uncertain() {
                value
            } else {
                expected.clone().unwrap_or(value)
            };
            self.define(var, expected, current);
            // Only paired components produced by a scientific-notation
            // split can use the subsequent sign/decimal normalization.
            if i<2 && var.kind()=="scalar" && self.bound(var).is_none()
                && r.is_some_and(|n| n.get("function")=="split" &&
                    n.field("arguments").is_some_and(|args|matches!(args.list().as_slice(),[sep,input,..] if matches!(sep.get("content"),"e"|"E"|"[eE]"|"[Ee]") && crate::extension::literal(*input).is_none()))){
                self.env.get_mut(&self.program.binding(var)).unwrap().relation=Relation::DecimalPart;
            }
            if (i < digits || r.is_some_and(|expr| expr.kind() == "readline_expression"))
                && var.kind() == "scalar"
            {
                self.env
                    .get_mut(&self.program.binding(var))
                    .unwrap()
                    .numeric = true;
            }
        }
        result
    }
    pub(super) fn assign_slice(&mut self, l: Expr<'_>, r: Expr<'_>) -> Ty {
        let result = self.sequence(r.list());
        let (Some(base), Some(keys)) = (l.field("hash"), l.child("quoted_word_list")) else {
            self.slice(l);
            return result;
        };
        let id = if let Some(var) = base.first().and_then(Expr::first) {
            if var.kind() == "block" {
                self.block(var, false);
                return result;
            }
            self.program.binding(var)
        } else {
            Binding::Named(format!("%{}", base.text().trim_start_matches('@')))
        };
        for (i, key) in keys.get("content").split_whitespace().enumerate() {
            let item = match &result {
                Tuple(xs) => xs.get(i).cloned().unwrap_or(Undef),
                Array(t) => t.clone().nullable(),
                _ => Unknown,
            };
            match self.binding_bound(&id).cloned() {
                Some(Hash(t)) => self.check_arg(r, &t, &item, "slice assignment"),
                Some(Record(fs) | Open(fs, _)) => match fs.get(key) {
                    Some((t, _)) => self.check_arg(r, t, &item, "slice assignment"),
                    None => {
                        self.out
                            .emit(keys.span(), "UnknownField", format!("unknown field {key}"))
                    }
                },
                _ => {}
            }
            self.write_binding(id.clone(), Some(key), &item, true);
        }
        result
    }
    fn slice(&mut self, n: Expr<'_>) -> Ty {
        let source = n.field("hashref").or_else(|| n.field("hash"));
        let t = match source {
            Some(v) if v.kind() == "slice_container_variable" => {
                match v.first().and_then(Expr::first) {
                    Some(block) if block.kind() == "block" => self.block(block, false),
                    Some(var) => self.expr(var),
                    None => {
                        let binding =
                            Binding::Named(format!("%{}", v.text().trim_start_matches('@')));
                        self.env
                            .get(&binding)
                            .map_or(Unknown, |s| s.current.clone())
                    }
                }
            }
            Some(v) => self.expr(v),
            None => Unknown,
        };
        let Some(keys) = n.child("quoted_word_list").filter(|_| source.is_some()) else {
            for arg in n
                .children()
                .into_iter()
                .filter(|x| source.is_none_or(|s| s.id() != x.id()))
            {
                self.list_value(arg);
            }
            self.out.emit(n.span(), "Unchecked", "dynamic slice");
            return Unknown;
        };
        let mut slots = vec![];
        for key in keys.get("content").split_whitespace() {
            slots.push(match &t {
                Record(fs) | Open(fs, _) => match fs.get(key) {
                    Some((v, true)) => v.clone().nullable(),
                    Some((v, false)) => v.clone(),
                    None => {
                        self.out
                            .emit(keys.span(), "UnknownField", format!("unknown field {key}"));
                        Unknown
                    }
                },
                Hash(v) => v.clone().nullable(),
                _ => Unknown,
            })
        }
        Tuple(slots)
    }
    // Unlike positional destructuring, collecting the elements actually
    // produced by either arm adds no undef padding for an empty arm.
    pub(super) fn produced_element(&mut self, n: Expr<'_>) -> Ty {
        if n.kind() == "conditional_expression" {
            if let (Some(cond), Some(a), Some(b)) = (
                n.field("condition"),
                n.field("consequent"),
                n.field("alternative"),
            ) {
                self.expr(cond);
                let initial = self.env.clone();
                let x = self.elements(Some(a));
                let left = std::mem::replace(&mut self.env, initial.clone());
                let y = self.elements(Some(b));
                self.merge(initial, left, self.env.clone(), &Void, &Void);
                return x.join(y);
            }
        }
        self.elements(Some(n))
    }
    pub(super) fn map_list(&mut self, n: Expr<'_>) -> Ty {
        let (Some(input), Some(cb)) = (n.field("list"), n.field("callback")) else {
            return Unknown;
        };
        let element = self.elements(Some(input));
        let relation = self.iterator_relation(input);
        let key = Binding::Named("$_".into());
        let old = self.env.insert(
            key.clone(),
            Slot {
                shape: None,
                relation,
                numeric: false,
                origins: Default::default(),
                def: cb.span(),
                current: element.clone(),
            },
        );
        let t = if n.text().starts_with("map") {
            if cb.kind() == "block" {
                let saved = self.env.clone();
                let stmts = cb.children();
                let ty = if let Some((last, prefix)) = stmts.split_last() {
                    for stmt in prefix {
                        self.expr(*stmt);
                    }
                    self.produced_element(if last.kind() == "expression_statement" {
                        last.first().unwrap_or(*last)
                    } else {
                        *last
                    })
                } else {
                    Never
                };
                self.restore_locals(saved);
                ty
            } else {
                self.produced_element(cb)
            }
        } else {
            self.expr(cb)
        };
        self.env.remove(&key);
        if let Some(s) = old {
            self.env.insert(key, s);
        }
        if n.text().starts_with("grep") {
            element.array()
        } else {
            t.array()
        }
    }
}

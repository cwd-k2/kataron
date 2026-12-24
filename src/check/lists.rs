//! Perl list context. A list of slots flattens at its use site, an
//! array reference occupies exactly one slot. Do not repeat evaluation.
use super::*;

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
                "array" | "hash" | "parenthesized_expression" | "list_expression" => true,
                "variable_declaration" => l
                    .field("variable")
                    .is_none_or(|v| matches!(v.kind(), "array" | "hash")),
                _ => false,
            })
        {
            return Int;
        }
        if let Context(scalar, _) = ty {
            return *scalar;
        }
        if matches!(ty, Tuple(_)) {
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
        match n.kind() {
            "array" | "array_deref_expression" => match self.array_type(n) {
                TupleRef(xs) => Tuple(xs),
                t => t,
            },
            "slice_expression" => self.slice(n),
            "map_grep_expression" => self.map_list(n),
            "parenthesized_expression" | "list_expression" => self.sequence(n.list()),
            _ => match self.expr(n) {
                Context(_, list) => *list,
                t => t,
            },
        }
    }
    pub(super) fn sequence(&mut self, nodes: Vec<Expr<'_>>) -> Ty {
        let mut slots = vec![];
        let mut spread = Never;
        for n in nodes {
            let ty = self.list_value(n);
            let expansion = matches!(
                n.kind(),
                "array" | "array_deref_expression" | "map_grep_expression"
            );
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
                Unknown if expansion => {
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
                    && r.is_some_and(|src| src.kind().ends_with("_call_expression")) =>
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
        for var in l.children() {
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
            self.define(var, expected, current)
        }
        result
    }
    fn slice(&mut self, n: Expr<'_>) -> Ty {
        let (Some(base), Some(keys)) = (n.field("hashref"), n.child("quoted_word_list")) else {
            self.out.emit(n.span(), "Unchecked", "dynamic slice");
            return Unknown;
        };
        let t = self.expr(base);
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
    pub(super) fn map_list(&mut self, n: Expr<'_>) -> Ty {
        let (Some(input), Some(cb)) = (n.field("list"), n.field("callback")) else {
            return Unknown;
        };
        let element = self.elements(Some(input));
        let key = Binding::Named("$_".into());
        let old = self.env.insert(
            key.clone(),
            Slot {
                origins: Default::default(),
                def: cb.span(),
                current: element.clone(),
            },
        );
        let t = self.expr(cb);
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

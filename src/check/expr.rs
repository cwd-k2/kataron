use super::*;
impl Check<'_> {
    pub(super) fn expr(&mut self, n: Expr<'_>) -> Ty {
        if n.declaration() {
            return Undef;
        }
        if self.depth >= 128 {
            self.out
                .emit(n.span(), "Unchecked", "expression nesting limit");
            return Unknown;
        }
        self.depth += 1;
        let ty = self.eval(n);
        self.depth -= 1;
        self.out.expressions.push((n.span(), ty.clone()));
        ty
    }
    fn eval(&mut self, n: Expr<'_>) -> Ty {
        let ir = self.program.instruction(n);
        let args = ir.inputs.as_slice();
        match ir.op {
            Op::Number(text) => {
                if text.starts_with("0x") || !text.contains(['.', 'e', 'E']) {
                    Int
                } else {
                    Num
                }
            }
            Op::String(name) if n.kind() == "bareword" && self.constants.contains_key(name) => {
                self.constants[name].clone()
            }
            Op::String(name) if n.kind() == "bareword" => {
                match self.names.get(name).map(|d| &d.body) {
                    Some(Static(s)) => match s.as_ref() {
                        crate::types::Static::Value(t) => t.clone(),
                        _ => Str,
                    },
                    _ if self.lookup(name).is_some() => self.call(n, Some((name, &[]))),
                    _ => {
                        // A bareword may be an imported constant or a call.
                        // Quoted strings and autoquoted hash keys stay Str.
                        self.body.uncertain = true;
                        self.out
                            .emit(n.span(), "Unchecked", format!("unresolved bareword {name}"));
                        Unknown
                    }
                }
            }
            Op::String(_)
                if n.kind() == "autoquoted_bareword"
                    && n.text().starts_with('-')
                    && self.constants.contains_key(n.text()[1..].trim()) =>
            {
                self.constants[n.text()[1..].trim()].clone()
            }
            Op::String(_) => Str,
            Op::Undef => Undef,
            Op::Bool(_) => Bool,
            Op::Read("$^T" | "$." | "$?") => Int,
            Op::Read(name) if name.starts_with("$$") => {
                self.dereference(n.first().and_then(Expr::first))
            }
            Op::Read(_) => self.read(n),
            Op::Declare => self.declare(n, None),
            Op::Assign(operator) => match args {
                [l, r] => self.assign(n, *l, *r, operator),
                _ => Unknown,
            },
            Op::Binary(op) => {
                let &[a, b] = args else { return Unknown };
                if op == "-"
                    && a.kind() == "bareword"
                    && b.kind() == "autoquoted_bareword"
                    && self.imports.contains_key(a.text())
                {
                    return self.call(n, Some((a.text(), &[b])));
                }
                let left = self.scalar(a);
                if op == "=~" && b.kind() == "substitution_regexp" && !b.text().ends_with('r') {
                    let key = self.program.binding(a);
                    let decimal = self
                        .env
                        .get(&key)
                        .is_some_and(|s| s.relation == Relation::DecimalPart)
                        && matches!(b.text(), r"s/^\+//" | r"s/^\-//" | r"s/^\./0./");
                    self.forget(&key);
                    self.body.facts.invalidate(a.text());
                    if decimal {
                        if let Some(slot) = self.env.get_mut(&key) {
                            slot.relation = Relation::DecimalPart;
                            slot.numeric = true;
                        }
                    }
                }
                if left == Never {
                    return Never;
                }
                let short = matches!(op, "&&" | "and" | "||" | "or" | "//");
                let old = short.then(|| self.env.clone());
                if short && op != "//" {
                    self.refine(a, matches!(op, "&&" | "and"))
                }
                let right = if short && b.text() == "()" {
                    Undef
                } else {
                    self.scalar(b)
                };
                if right == Never
                    && matches!(op, "&&" | "and")
                    && a.get("function") == "push"
                    && a.field("arguments").is_some_and(|v| {
                        v.list().iter().skip(1).any(|x| {
                            matches!(
                                x.kind(),
                                "anonymous_array_expression"
                                    | "anonymous_hash_expression"
                                    | "number"
                                    | "string_literal"
                            )
                        })
                    })
                {
                    // push returns the positive new length when at least one
                    // scalar was appended, so the terminating arm is mandatory.
                    return Never;
                }
                if let Some(old) = old {
                    let rhs = self.env.clone();
                    self.env = old.clone();
                    if op != "//" {
                        self.refine(a, matches!(op, "||" | "or"));
                    }
                    self.merge(old, self.env.clone(), rhs, &left, &right);
                } else if right == Never {
                    return Never;
                }
                self.binary(n, op, left, right)
            }
            Op::Unary(op) => {
                let t = args.first().map_or(Unknown, |e| {
                    if matches!(op, "!" | "not") && e.kind() == "hash_element_expression" {
                        self.subscript(*e, false, true)
                    } else {
                        self.expr(*e)
                    }
                });
                match op {
                    "!" | "not" => Bool,
                    "+" => t,
                    "-" => rules::negate(t, &self.given),
                    _ => Unknown,
                }
            }
            Op::Builtin(name) | Op::Call(name) => self.call(n, Some((name, args))),
            Op::Branch { .. } | Op::Select => self.branch(n, false),
            Op::Block => self.block(n, false),
            Op::ArrayRef => self.capture(n, false),
            Op::HashRef => self.record(args.to_vec()),
            Op::Return => {
                let val = n.first();
                let t = val.map_or(Undef, |e| self.result(e));
                self.check_result(val, n, &t, true);
                Never
            }
            Op::Source => self.source_expr(n),
        }
    }

    fn source_expr(&mut self, n: Expr<'_>) -> Ty {
        let first = || n.first();
        match n.kind() {
            "stub_expression" if n.text() == "()" => Tuple(vec![]),
            "anonymous_subroutine_expression" => self.closure(n, &[]),
            "scalar_deref_expression" => self.dereference(n.first()),
            "quoted_word_list" => Tuple(n.get("content").split_whitespace().map(|_| Str).collect()),
            "hash" => self.read(n),
            "array" | "array_deref_expression" => {
                self.array_type(n);
                Int
            }
            "parenthesized_expression" | "expression_statement" => {
                first().map_or(Undef, |x| self.expr(x))
            }
            "list_expression" => n
                .children()
                .into_iter()
                .map(|x| self.expr(x))
                .last()
                .unwrap_or(Undef),
            "map_grep_expression" => {
                self.map_list(n);
                Int
            }
            "slice_expression" => self.list_value(n),
            "refgen_expression"
                if first().is_some_and(|x| {
                    matches!(
                        x.kind(),
                        "hash_element_expression"
                            | "array_element_expression"
                            | "anonymous_array_expression"
                            | "anonymous_hash_expression"
                            | "string_literal"
                            | "number"
                    )
                }) =>
            {
                ScalarRef(Box::new(self.expr(first().unwrap())))
            }
            "refgen_expression" if first().is_some_and(|x| x.kind() == "scalar") => {
                ScalarRef(Box::new(self.read(first().unwrap())))
            }
            "refgen_expression" if first().is_some_and(|x| x.kind() == "array") => {
                let v = first().unwrap();
                let fixed = self.env.get(&self.program.binding(v)).is_some_and(|slot| {
                    matches!(self.out.storage.get(&slot.def.start), Some(Tuple(_)))
                });
                match self.array_type(v) {
                    Tuple(ts) if fixed => TupleRef(ts),
                    Tuple(ts) => ts.into_iter().fold(Never, Ty::join).array(),
                    t => t,
                }
            }
            "refgen_expression" if first().is_some_and(|x| x.kind() == "hash") => {
                self.read(first().unwrap())
            }
            "hash_element_expression" | "array_element_expression" => self.element(n, false),
            "method_call_expression" | "coderef_call_expression" => self.call(n, None),
            "refgen_expression" if first().is_some_and(|x| x.kind() == "function") => {
                let name = first().unwrap();
                if let Some(f) = self.lookup(name.text().trim_start_matches('&')) {
                    let t = Fn(Box::new(f.sig));
                    self.symbol(name, t.clone(), f.def, false);
                    t
                } else {
                    Unknown
                }
            }
            "for_statement"
            | "loop_statement"
            | "cstyle_for_statement"
            | "postfix_for_expression"
            | "postfix_loop_expression" => self.iteration(n),
            "loopex_expression"
                if matches!(n.text(), "last" | "next" | "redo")
                    && !self.body.loop_exits.is_empty() =>
            {
                self.body
                    .loop_exits
                    .last_mut()
                    .unwrap()
                    .push(self.env.clone());
                Never
            }
            "preinc_expression" | "postinc_expression" => self.increment(n),
            "do_expression" if n.text().starts_with("try") && n.child("block").is_some() => {
                // An imported block callback owns its returns. Exceptions
                // are caught and the result can be undefined.
                let outer = std::mem::take(&mut self.body);
                let tail = self.block(n.child("block").unwrap(), true);
                let body = std::mem::replace(&mut self.body, outer);
                self.body.uncertain = true;
                self.body.writes.extend(body.writes.iter().copied());
                body.result_type(tail).nullable()
            }
            "do_expression" if n.child("block").is_some() => {
                self.block(n.child("block").unwrap(), false)
            }
            "sort_expression" => self.sorted(n),
            "anonymous_slice_expression" => self.list_slice(n),
            "comment" | "pod" | "version" | "use_statement" => Void,
            _ => {
                for x in n.children() {
                    self.expr(x);
                }
                if n.kind().ends_with("_expression") {
                    self.body.uncertain = true;
                    self.out
                        .emit(n.span(), "Unchecked", format!("cannot verify {}", n.kind()));
                }
                Unknown
            }
        }
    }
    fn dereference(&mut self, base: Option<Expr<'_>>) -> Ty {
        match base.map_or(Unknown, |x| self.expr(x)) {
            ScalarRef(t) => *t,
            _ => Unknown,
        }
    }
    pub(super) fn numeric_text(&self, n: Expr<'_>) -> bool {
        if n.text() == r#""$]""# {
            return true;
        }
        if n.kind() == "scalar" {
            return self.env.get(&self.program.binding(n)).is_some_and(|slot| {
                slot.numeric || matches!(slot.relation, Relation::HashKey | Relation::KeyOf(_))
            });
        }
        if n.kind() == "conditional_expression"
            && ["consequent", "alternative"].iter().all(|field| {
                n.field(field).is_some_and(|v| {
                    self.numeric_text(v)
                        || (v.get("operator") == "-"
                            && v.get("left") == "0"
                            && v.field("right").is_some_and(|x| self.numeric_text(x)))
                })
            })
        {
            return true;
        }
        if n.kind() == "array_element_expression" {
            return n
                .first()
                .and_then(|base| self.env.get(&self.element_binding(n, base)))
                .is_some_and(|s| s.numeric);
        }
        if n.kind() == "conditional_expression"
            && n.field("consequent")
                .is_some_and(|e| e.first().is_some_and(|base| base.text() == "$ENV"))
            && n.field("alternative").is_some_and(|e| e.kind() == "number")
        {
            return true;
        }
        if matches!(self.program.instruction(n).op, Op::Builtin("shift" | "pop")) {
            return n
                .first()
                .and_then(|v| self.env.get(&self.program.binding(v)))
                .is_some_and(|s| s.numeric);
        }
        if n.get("function") == "split" {
            let args = n.field("arguments").map_or_else(Vec::new, Expr::list);
            if let [delim, input, ..] = args.as_slice() {
                let separator = delim.get("content");
                return separator.contains('.')
                    && (self.numeric_text(*input)
                        || self.body.facts.version_sources.contains(input.text()));
            }
        }
        if n.get("function") == "sprintf" {
            return n
                .field("arguments")
                .and_then(|a| a.list().first().copied())
                .is_some_and(|fmt| {
                    matches!(
                        crate::extension::literal(fmt),
                        Some("%d" | "%u" | "%f" | "%i")
                    )
                });
        }
        crate::extension::literal(n).is_some_and(|s| s.trim().parse::<f64>().is_ok())
    }
    fn binary(&mut self, n: Expr<'_>, op: &str, a: Ty, b: Ty) -> Ty {
        if matches!(op, "eq" | "ne") {
            if let Some(left) = n.field("left").filter(|_| {
                n.field("right")
                    .and_then(crate::extension::literal)
                    .is_some()
            }) {
                if let Some(pos) = self
                    .env
                    .get(&self.program.binding(left))
                    .and_then(|s| self.body.inputs.get(&s.def.start))
                {
                    self.body.text_cases.insert(*pos);
                }
            }
        }
        if matches!(
            op,
            "+" | "-" | "*" | "/" | "%" | "**" | "<=>" | "==" | "!=" | "<" | ">" | "<=" | ">="
        ) {
            if let (Some(left), Some(right)) = (n.field("left"), n.field("right")) {
                // Numeric equality also compares reference identities. A
                // pair of unknowns supplies no evidence for a Num parameter.
                let equality = matches!(op, "==" | "!=");
                if a == Unknown && (!equality || matches!(b, Int | Num | Bool)) {
                    self.constrain(left, &Num)
                }
                if b == Unknown && (!equality || matches!(a, Int | Num | Bool)) {
                    self.constrain(right, &Num)
                }
            }
            let code_identity = matches!(op, "==" | "!=")
                && (["left", "right"]
                    .iter()
                    .any(|f| n.get(f).starts_with(r"\&"))
                    || matches!((a.defined(), b.defined()), (Fn(_), Fn(_))));
            let identity = matches!(op, "==" | "!=")
                && ["left", "right"].iter().all(|field| {
                    n.field(field).is_some_and(|site| {
                        matches!(
                            self.external(site.get("function")),
                            Some(external::Behavior::Address)
                        ) && site.field("arguments").is_some_and(|a| a.list().len() == 1)
                    })
                });
            for (t, field) in [(&a, "left"), (&b, "right")] {
                if *t == Unknown
                    || *t == Bool
                    || matches!(op, "==" | "!=")
                        && matches!(t,Union(ts) if ts.iter().all(|v|matches!(v,Fn(_)|Int|Num|Bool|Array(_)|TupleRef(_)|ScalarRef(_)|Record(_)|Open(..)|Hash(_))))
                    || matches!(
                        t,
                        Fn(_)
                            | Array(_)
                            | TupleRef(_)
                            | ScalarRef(_)
                            | Record(_)
                            | Open(..)
                            | Hash(_)
                    ) && matches!(op, "==" | "!=")
                {
                    continue;
                }
                if let Some(site) = n.field(field) {
                    if code_identity && matches!(t.defined(), Fn(_))
                        || identity && *t != Undef
                        || self.numeric_text(site)
                        || site.kind() == "postinc_expression" && *t == Undef
                        || site.kind() == "hash_element_expression"
                            && site.first().is_some_and(|base| base.text() == "$ENV")
                            && self.body.counters.contains(site.text())
                        || op == "+"
                            && n.get("left") == "0"
                            && field == "right"
                            && crate::extension::literal(site).is_none()
                            && (*t == Str
                                || matches!(t, Union(arms) if arms.iter().all(|a| matches!(a, Int | Num | Str | Undef))))
                    {
                        continue;
                    }
                }
                self.expect(n, &Num, t, "numeric operand");
            }
        }
        rules::binary(op, a, b, &self.given)
    }
    pub(super) fn array_type(&mut self, n: Expr<'_>) -> Ty {
        if n.text().starts_with("@$") {
            if let Some(x) = n.first().and_then(Expr::first) {
                return self.read(x);
            }
        }
        if n.kind() == "array_deref_expression" {
            return n.first().map_or(Unknown, |x| self.expr(x));
        }
        self.read(n)
    }
    // A literal hash and a reference to a lexical hash expose the same
    // known fields. Still visit every expression when a key is dynamic.
    fn record(&mut self, items: Vec<Expr<'_>>) -> Ty {
        let mut fields = crate::types::Fields::new();
        let mut items = items.as_slice();
        let mut tail = None;
        if let Some((head, rest)) = items.split_first() {
            if head.kind() == "hash" && head.text().starts_with("%$") {
                let base = head
                    .first()
                    .and_then(Expr::first)
                    .map_or(Unknown, |v| self.read(v));
                match base {
                    Record(fs) => fields = fs,
                    Open(fs, r) => {
                        fields = fs;
                        tail = Some(r)
                    }
                    _ => return Unknown,
                }
                items = rest;
            }
        }
        let mut known = items.len() % 2 == 0;
        for pair in items.chunks(2) {
            let key = crate::extension::literal(pair[0]);
            if key.is_none() {
                self.expr(pair[0]);
                known = false;
            }
            if let Some(value) = pair.get(1) {
                let t = if value.kind() == "do_expression" {
                    self.scalar(*value)
                } else {
                    self.expr(*value)
                };
                if matches!(value.kind(), "array" | "hash" | "list_expression") {
                    known = false;
                }
                if let Some(k) = key {
                    fields.insert(k.to_owned(), (t, false));
                }
            }
        }
        if !known {
            Unknown
        } else if let Some(r) = tail {
            Open(fields, r)
        } else {
            Record(fields)
        }
    }
    fn assign(&mut self, n: Expr<'_>, l: Expr<'_>, r: Expr<'_>, operator: &str) -> Ty {
        if matches!(
            l.kind(),
            "parenthesized_expression" | "list_expression" | "stub_expression"
        ) {
            return self.unpack(l, Some(r));
        }
        if l.kind() == "slice_expression" {
            return builtins::contexts(Int, self.assign_slice(l, r));
        }
        if l.kind() == "localization_expression" {
            if let Some(slice) = l.child("slice_expression") {
                return builtins::contexts(Int, self.assign_slice(slice, r));
            }
        }
        if l.kind() == "localization_expression"
            && l.first()
                .is_some_and(|v| matches!(v.kind(), "array" | "hash"))
        {
            return self.sequence(r.list());
        }
        if l.kind() == "variable_declaration" {
            return self.declare(l, Some(r));
        }
        let binding = self.program.binding(l);
        let declared = self
            .env
            .get(&binding)
            .and_then(|slot| self.out.storage.get(&slot.def.start))
            .cloned();
        let mut t = match l.kind() {
            "array" if l.text().starts_with("@$") => self.array_initializer(r, None),
            "array" => self.array_initializer(r, declared.as_ref()),
            "hash" if r.kind() == "parenthesized_expression" => self.record(r.list()),
            "hash" if r.text() != "()" => {
                self.list_value(r);
                Hash(Box::new(Unknown))
            }
            "hash" if r.text() == "()" => declared
                .clone()
                .unwrap_or_else(|| Record(Default::default())),
            _ => self.scalar(r),
        };
        if l.kind() == "scalar_deref_expression" || l.text().starts_with("$$") {
            let target = self.scalar(l);
            self.check_arg(r, &target, &t, "reference assignment");
            self.out.writes.insert(l.span().start, target);
            self.body.facts = Default::default();
            if let Some(base) = l.first().and_then(|x| {
                if x.kind() == "scalar" {
                    Some(x)
                } else {
                    x.first()
                }
            }) {
                self.write_binding(self.program.binding(base), None, &t, false)
            }
            return t;
        }
        if t == Never {
            return Never;
        }
        if t == Void {
            self.out
                .emit(r.span(), "VoidUse", "cannot store a Void result")
        }
        let element = matches!(
            l.kind(),
            "hash_element_expression" | "array_element_expression"
        );
        let target = if element {
            self.element(l, true)
        } else {
            self.read(l)
        };
        if operator != "=" {
            let prior = if element
                && matches!(operator, "+=" | "-=")
                && l.first()
                    .is_some_and(|v| self.binding_bound(&self.element_binding(l, v)).is_none())
                && target.defined() == Num
            {
                Num
            } else if target == Undef
                && matches!(operator, "+=" | "-=" | "*=")
                && self.bound(l).is_none()
                && self.env.contains_key(&binding)
            {
                Int
            } else {
                target.clone()
            };
            t = self.binary(n, operator.trim_end_matches('='), prior, t)
        }
        if element {
            self.body.counters.remove(l.text());
            // Defaults widen the current value of an inferred field.
            // An explicit storage contract still bounds every assignment.
            let defaulting = matches!(operator, "||=" | "//=")
                && l.first().is_some_and(|base| {
                    let key = self.element_binding(l, base);
                    self.env.contains_key(&key) && self.binding_bound(&key).is_none()
                });
            if !defaulting {
                self.check_arg(r, &target, &t, "element assignment");
            }
            self.out.writes.insert(l.span().start, target);
            self.store_element(l, &t);
            return t;
        }
        self.body.facts.invalidate(l.text());
        if self.env.contains_key(&binding) {
            let next = if let Some(want) = declared {
                self.check_arg(r, &want, &t, "assignment");
                if !t.uncertain()
                    && (want.accepts(&t) != Verdict::Ok
                        || matches!(want, Array(_) | Hash(_) | Record(_) | Open(..)))
                {
                    want
                } else {
                    t.clone()
                }
            } else {
                t.clone()
            };
            let numeric = self.numeric_text(r) && operator == "=";
            let accumulator =
                matches!(operator, "+=" | "-=") && target == Undef && self.bound(l).is_none();
            self.forget(&binding);
            self.relate(l, r);
            let slot = self.env.get_mut(&binding).unwrap();
            slot.numeric = numeric;
            if accumulator {
                slot.relation = Relation::Accumulator;
            }
            slot.current = next;
            self.alias(l, r);
        }
        t
    }
    fn declare(&mut self, l: Expr<'_>, rhs: Option<Expr<'_>>) -> Ty {
        let Some(var) = l.field("variable") else {
            return self.unpack(l, rhs);
        };
        let annotation = self.annotation(var);
        let mut t = match (var.kind(), rhs, &annotation) {
            ("hash", Some(r), Some(t @ Hash(_))) if r.text() == "()" => t.clone(),
            ("hash", Some(r), _) if r.text() == "()" && l.text().starts_with("our") => {
                Hash(Box::new(Never))
            }
            ("hash", Some(r), _) if r.text() == "()" => Record(Default::default()),
            ("hash", Some(r), _) if r.kind() == "parenthesized_expression" => self.record(r.list()),
            ("hash", Some(r), _) => {
                self.list_value(r);
                Hash(Box::new(Unknown))
            }
            ("array", Some(r), expected) => self.array_initializer(r, expected.as_ref()),
            ("array" | "hash", None, Some(t)) => t.clone(),
            (_, Some(r), Some(TupleRef(_))) if r.kind() == "anonymous_array_expression" => {
                self.capture(r, true)
            }
            (_, Some(r), Some(Fn(sig))) if r.kind() == "anonymous_subroutine_expression" => {
                self.closure(r, &sig.args)
            }
            (_, Some(r), _) => self.scalar(r),
            ("array", None, _) if l.text().starts_with("my") => Never.array(),
            ("array", None, _) => Unknown.array(),
            ("hash", None, _) => Hash(Box::new(Unknown)),
            _ => Undef,
        };
        if t == Never {
            return Never;
        }
        if let Some(r) = rhs.filter(|_| t == Void) {
            self.out
                .emit(r.span(), "VoidUse", "cannot store a Void result");
        }
        if let (Some(want), Some(r)) = (&annotation, rhs) {
            self.check_arg(r, want, &t, "initializer");
            // Retain the storage bound for later writes without granting evidence
            // for an initializer whose type is still unknown.
            if !t.uncertain()
                && (matches!(
                    want,
                    Array(_) | Record(_) | Open(..) | Hash(_) | Data(..) | Constraint(..)
                ) || want.accepts(&t) != Verdict::Ok)
            {
                t = want.clone()
            }
        }
        let numeric = rhs.is_some_and(|r| self.numeric_text(r));
        self.define(var, annotation, t.clone());
        if numeric {
            self.env
                .get_mut(&self.program.binding(var))
                .unwrap()
                .numeric = true;
        }
        if let Some(rhs) = rhs {
            self.relate(var, rhs);
            self.alias(var, rhs)
        }
        t
    }
}

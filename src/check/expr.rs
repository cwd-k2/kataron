use super::*;

fn array_slot(container: Ty, index: &str, write: bool) -> Ty {
    match container {
        Tuple(xs) | TupleRef(xs) => {
            if let Ok(i) = index.parse::<isize>() {
                let offset = if i < 0 {
                    xs.len().checked_sub(i.unsigned_abs())
                } else {
                    Some(i as usize)
                };
                offset.and_then(|i| xs.get(i).cloned()).unwrap_or(Undef)
            } else {
                xs.into_iter().fold(Undef, Ty::join)
            }
        }
        Array(t) if write => *t,
        Array(t) => t.nullable(),
        _ => unreachable!("array slot requires an array or tuple"),
    }
}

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
            Op::String(_) => Str,
            Op::Undef => Undef,
            Op::Bool(_) => Bool,
            Op::Read(name) if name.starts_with("$ENV") => Str.nullable(),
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
                let left = self.scalar(a);
                if left == Never {
                    return Never;
                }
                let short = matches!(op, "&&" | "and" | "||" | "or" | "//");
                let old = short.then(|| self.env.clone());
                if short && op != "//" {
                    self.refine(a, matches!(op, "&&" | "and"))
                }
                let right = self.scalar(b);
                if let Some(old) = old {
                    self.merge(old.clone(), old, self.env.clone(), &left, &right);
                } else if right == Never {
                    return Never;
                }
                self.binary(n, op, left, right)
            }
            Op::Unary(op) => {
                let t = args.first().map_or(Unknown, |e| self.expr(*e));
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
            "for_statement" => {
                let env = self.env.clone();
                let elem = self.elements(n.field("list"));
                if let Some(v) = n.field("variable") {
                    self.define(v, Some(elem.clone()), elem)
                }
                if let Some(b) = n.field("block") {
                    self.block(b, false);
                }
                self.env = env;
                Unknown
            }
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
    fn binary(&mut self, n: Expr<'_>, op: &str, a: Ty, b: Ty) -> Ty {
        if matches!(
            op,
            "+" | "-" | "*" | "/" | "%" | "**" | "<=>" | "==" | "!=" | "<" | ">" | "<=" | ">="
        ) {
            if let (Some(left), Some(right)) = (n.field("left"), n.field("right")) {
                if a == Unknown {
                    self.constrain(left, &Num)
                }
                if b == Unknown {
                    self.constrain(right, &Num)
                }
            }
            for t in [&a, &b] {
                if *t != Unknown {
                    self.expect(n, &Num, t, "numeric operand")
                }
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
    pub(super) fn elements(&mut self, n: Option<Expr<'_>>) -> Ty {
        let mut t = Never;
        if let Some(n) = n {
            for item in n.list() {
                let ty = if item.kind() == "array" {
                    match self.array_type(item) {
                        Array(u) => *u,
                        Tuple(xs) | TupleRef(xs) => xs.into_iter().fold(Never, Ty::join),
                        _ => Unknown,
                    }
                } else {
                    self.expr(item)
                };
                self.array_items.insert(item.span().start, ty.clone());
                t = t.join(ty)
            }
        }
        t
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
                let t = self.expr(*value);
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
    // The grammar distinguishes $x{...} from $x->{...}, including
    // nested subscripts and method calls inside a key.
    pub(super) fn element_binding(&self, n: Expr<'_>, base: Expr<'_>) -> Binding {
        if base.kind() == "container_variable" {
            if let Some(name) = base.text().strip_prefix('$') {
                let sigil = if n.kind() == "array_element_expression" {
                    "@"
                } else {
                    "%"
                };
                return Binding::Named(format!("{sigil}{name}"));
            }
        }
        self.program.binding(base)
    }
    fn element(&mut self, n: Expr<'_>, write: bool) -> Ty {
        let Some(base) = n.first() else {
            return Unknown;
        };
        let binding = self.element_binding(n, base);
        let direct = binding != self.program.binding(base);
        let slot = self.env.get(&binding);
        let bound = self
            .binding_bound(&binding)
            .filter(|t| {
                matches!(
                    t,
                    Record(_) | Open(..) | Array(_) | Hash(_) | TupleRef(_) | Tuple(_)
                )
            })
            .cloned();
        let container = if binding == Binding::Named("%ENV".into()) {
            Hash(Box::new(Str))
        } else if direct {
            slot.map_or(Unknown, |s| s.current.clone())
        } else {
            self.expr(base)
        };
        let extend = write && bound.is_none() && matches!(container, Record(_));
        let container = if write {
            bound.unwrap_or(container)
        } else {
            container
        };
        if let Some(i) = n.field("index") {
            let t = self.expr(i);
            self.expect(i, &Int, &t, "index")
        }
        match container {
            Union(arms)
                if n.kind() == "array_element_expression"
                    && arms
                        .iter()
                        .all(|arm| matches!(arm, Tuple(_) | TupleRef(_) | Array(_))) =>
            {
                let items = arms
                    .into_iter()
                    .map(|arm| array_slot(arm, n.get("index"), write));
                if write {
                    // A write has to satisfy every possible array shape.
                    Intersection(items.collect())
                } else {
                    items.fold(Never, Ty::join)
                }
            }
            t @ (Tuple(_) | TupleRef(_) | Array(_)) => array_slot(t, n.get("index"), write),
            Hash(t) => {
                if write {
                    *t
                } else {
                    t.nullable()
                }
            }
            Open(fs, _) | Record(fs) => {
                let Some(key) = n.field("key") else {
                    return Unknown;
                };
                let literal = matches!(
                    key.kind(),
                    "autoquoted_bareword" | "bareword" | "string_literal"
                ) || key.kind() == "interpolated_string_literal"
                    && !key.text().contains(['$', '@', '\\']);
                if !literal {
                    self.expr(key);
                    self.out.emit(key.span(), "Unchecked", "dynamic record key");
                    return Unknown;
                }
                let key = key.text().trim_matches(['\'', '"']);
                match fs.get(key) {
                    Some((t, opt)) => {
                        if *opt && !write {
                            t.clone().nullable()
                        } else {
                            t.clone()
                        }
                    }
                    None if extend => Unknown,
                    None => {
                        self.out
                            .emit(n.span(), "UnknownField", format!("unknown field {key}"));
                        Unknown
                    }
                }
            }
            Unknown => Unknown,
            t => {
                self.out
                    .emit(n.span(), "TypeMismatch", format!("cannot index {t}"));
                Unknown
            }
        }
    }
    fn assign(&mut self, n: Expr<'_>, l: Expr<'_>, r: Expr<'_>, operator: &str) -> Ty {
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
            "array" => self.array_initializer(r, declared.as_ref()),
            "hash" if r.kind() == "parenthesized_expression" => self.record(r.list()),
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
            t = self.binary(n, operator.trim_end_matches('='), target.clone(), t)
        }
        if element {
            self.check_arg(r, &target, &t, "element assignment");
            self.out.writes.insert(l.span().start, target);
            if let Some(base) = l.first() {
                self.write_binding(
                    self.element_binding(l, base),
                    l.field("key").map(|k| k.text()),
                    &t,
                    true,
                )
            }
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
            self.env.get_mut(&binding).unwrap().current = next;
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
        self.define(var, annotation, t.clone());
        if let Some(rhs) = rhs {
            self.alias(var, rhs)
        }
        t
    }
}

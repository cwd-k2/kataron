use super::*;
use crate::signature;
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
        let first = || n.first();
        match n.kind() {
            "anonymous_subroutine_expression" => self.closure(n, &[]),
            "number" => {
                if n.text().starts_with("0x") || !n.text().contains(['.', 'e', 'E']) {
                    Int
                } else {
                    Num
                }
            }
            "string_literal"
            | "interpolated_string_literal"
            | "autoquoted_bareword"
            | "bareword" => Str,
            "undef_expression" => Undef,
            "boolean" | "boolean_literal" => Bool,
            "scalar" if n.text().starts_with("$ENV") => Str.nullable(),
            "scalar" => self.read(n),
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
            "variable_declaration" => self.declare(n, None),
            "assignment_expression" => self.assign(n),
            "anonymous_array_expression" => self.elements(first()).array(),
            "anonymous_hash_expression" => self.record(first().map_or_else(Vec::new, Expr::list)),
            "refgen_expression" if first().is_some_and(|x| x.kind() == "hash") => {
                self.read(first().unwrap())
            }
            "hash_element_expression" | "array_element_expression" => self.element(n, false),
            "binary_expression"
            | "equality_expression"
            | "relational_expression"
            | "lowprec_logical_expression" => {
                let (Some(a), Some(b)) = (n.field("left"), n.field("right")) else {
                    return Unknown;
                };
                let left = self.expr(a);
                if left == Never {
                    return Never;
                }
                let op = n.get("operator");
                let old = self.env.clone();
                if matches!(op, "&&" | "and" | "||" | "or") {
                    self.refine(a, matches!(op, "&&" | "and"))
                }
                let right = self.expr(b);
                if matches!(op, "&&" | "and" | "||" | "or" | "//") {
                    self.merge(old.clone(), old, self.env.clone(), &left, &right);
                } else if right == Never {
                    return Never;
                }
                self.binary(n, n.get("operator"), left, right)
            }
            "logical_not_expression" | "unary_expression" => {
                let t = first().map_or(Unknown, |e| self.expr(e));
                match n.get("operator") {
                    "!" | "not" => Bool,
                    "+" => t,
                    "-" => rules::negate(t, &self.given),
                    _ => Unknown,
                }
            }
            "conditional_statement"
            | "postfix_conditional_expression"
            | "conditional_expression" => self.branch(n, false),
            "block" => self.block(n, false),
            "return_expression" => {
                let val = first();
                let t = val.map_or(Undef, |e| self.expr(e));
                self.check_result(val, n, &t, true);
                Never
            }
            "method_call_expression"
            | "function_call_expression"
            | "ambiguous_function_call_expression"
            | "func1op_call_expression"
            | "func0op_call_expression"
            | "coderef_call_expression" => self.call(n),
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
    fn binary(&mut self, n: Expr<'_>, op: &str, a: Ty, b: Ty) -> Ty {
        if matches!(
            op,
            "+" | "-" | "*" | "/" | "%" | "**" | "<=>" | "==" | "!=" | "<" | ">" | "<=" | ">="
        ) {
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
        self.read(n)
    }
    fn elements(&mut self, n: Option<Expr<'_>>) -> Ty {
        let mut t = Never;
        if let Some(n) = n {
            for item in n.list() {
                let ty = if item.kind() == "array" {
                    match self.array_type(item) {
                        Array(u) => *u,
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
        if known { Record(fields) } else { Unknown }
    }
    fn element(&mut self, n: Expr<'_>, write: bool) -> Ty {
        let Some(base) = n.first() else {
            return Unknown;
        };
        let name = base.text();
        let container = if name == "$ENV" {
            Hash(Box::new(Str))
        } else if !n.text().contains("->") && name.starts_with('$') {
            let sigil = if n.kind() == "array_element_expression" {
                "@"
            } else {
                "%"
            };
            self.env
                .get(&format!("{sigil}{}", &name[1..]))
                .map(|s| s.current.clone())
                .unwrap_or(Unknown)
        } else {
            self.expr(base)
        };
        if let Some(i) = n.field("index") {
            let t = self.expr(i);
            self.expect(i, &Int, &t, "index")
        }
        match container {
            Array(t) | Hash(t) => {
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
    fn assign(&mut self, n: Expr<'_>) -> Ty {
        let (Some(l), Some(r)) = (n.field("left"), n.field("right")) else {
            return Unknown;
        };
        if l.kind() == "variable_declaration" {
            return self.declare(l, Some(r));
        }
        let mut t = self.expr(r);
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
        if n.get("operator") != "=" {
            t = self.binary(
                n,
                n.get("operator").trim_end_matches('='),
                target.clone(),
                t,
            )
        }
        if element {
            self.check_arg(r, &target, &t, "element assignment")
        } else if let Some(slot) = self.env.get(l.text()).cloned() {
            if let Some(want) = &slot.declared {
                self.check_arg(r, want, &t, "assignment")
            }
            let next = if let Some(want) = slot.declared {
                if want.accepts(&t) != Verdict::Ok
                    || matches!(want, Array(_) | Hash(_) | Record(_) | Open(..))
                {
                    want
                } else {
                    t.clone()
                }
            } else {
                t.clone()
            };
            self.env.get_mut(l.text()).unwrap().current = next;
        }
        t
    }
    fn declare(&mut self, l: Expr<'_>, rhs: Option<Expr<'_>>) -> Ty {
        let Some(var) = l.field("variable") else {
            if let Some(r) = rhs {
                self.expr(r);
            }
            self.out
                .emit(l.span(), "Unchecked", "destructuring declaration");
            return Unknown;
        };
        let annotation = l.annotation(self.out).and_then(|ann| {
            if var.kind() != "scalar" {
                self.out.emit(
                    ann.span(),
                    "InvalidType",
                    ":T requires a scalar or subroutine",
                );
                return None;
            }
            match signature::scoped_value(ann.get("value"), self.names, &self.params) {
                Ok(ty) => Some(ty),
                Err(e) => {
                    self.out.emit(ann.span(), "InvalidType", e);
                    None
                }
            }
        });
        let mut t = match (var.kind(), rhs, &annotation) {
            ("hash", Some(r), _) if r.kind() == "parenthesized_expression" => self.record(r.list()),
            ("array", Some(r), _) => self.elements(Some(r)).array(),
            (_, Some(r), Some(Fn(sig))) if r.kind() == "anonymous_subroutine_expression" => {
                self.closure(r, &sig.args)
            }
            (_, Some(r), _) => self.expr(r),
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
            if matches!(want, Array(_) | Record(_) | Open(..) | Hash(_) | Data(..))
                || want.accepts(&t) != Verdict::Ok
            {
                t = want.clone()
            }
        }
        self.define(var, annotation, t.clone());
        t
    }
}

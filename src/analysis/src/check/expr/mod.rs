mod assignment;
mod local;
pub(super) mod numeric;
use super::*;
impl Check<'_> {
    pub(super) fn expr(&mut self, n: Expr<'_>) -> Ty {
        self.typed_expr(n, |c| c.eval(n))
    }

    // A probe permits a missing key (exists, defined, or an intermediate
    // lookup on a flexible record). Keep its own expression range even
    // when the parent uses a different lookup policy.
    pub(super) fn probe_element(&mut self, n: Expr<'_>) -> Ty {
        self.typed_expr(n, |c| c.subscript(n, false, true))
    }

    pub(super) fn typed_expr(&mut self, n: Expr<'_>, evaluate: impl FnOnce(&mut Self) -> Ty) -> Ty {
        if n.declaration() {
            return Undef;
        }
        if self.depth >= 128 {
            self.out
                .emit(n.span(), "Unchecked", "expression nesting limit");
            return Unknown;
        }
        self.depth += 1;
        let ty = evaluate(self);
        self.finish_ambient_access(n);
        self.depth -= 1;
        self.out.expressions.push((n.span(), ty.clone()));
        ty
    }
    fn eval(&mut self, n: Expr<'_>) -> Ty {
        if matches!(n.kind(), "match_regexp" | "substitution_regexp") {
            self.invalidate_captures();
        }
        let ir = self.program.instruction(n);
        let args = ir.inputs.as_slice();
        match ir.op {
            Op::Number(text) => numeric::literal(text),
            Op::String("__CLASS__") if self.layouts.is_native(&self.pkg) => Str,
            Op::String(name) if n.kind() == "bareword" => {
                if let Some(t) = self.constant(name) {
                    return t.clone();
                }
                match self
                    .annotations
                    .local_body(name, n.span().start)
                    .or_else(|| self.names.get(name).map(|d| &d.body))
                {
                    Some(Static(s)) => match s.as_ref() {
                        crate::types::Static::Value(t) => t.clone(),
                        _ => Str,
                    },
                    _ if self.lookup(name).is_some() || self.known_function(name) => {
                        self.call(n, Some((name, &[])))
                    }
                    _ => {
                        // A bareword may be an imported constant or a call.
                        // Quoted strings and autoquoted hash keys stay Str.
                        self.unknown_effect();
                        self.out
                            .emit(n.span(), "Unchecked", format!("unresolved bareword {name}"));
                        Unknown
                    }
                }
            }
            Op::String(_) if n.kind() == "autoquoted_bareword" => n
                .text()
                .strip_prefix('-')
                .and_then(|name| self.constant(name.trim()))
                .cloned()
                .unwrap_or(Str),
            Op::String(_) if n.kind() == "interpolated_string_literal" => {
                // The result is text, but embedded subscripts still read
                // fields and evaluate their index expressions.
                if let Some(content) = n.field("content") {
                    for part in content.children() {
                        match part.kind() {
                            "scalar"
                            | "array"
                            | "hash_element_expression"
                            | "array_element_expression" => {
                                let part_type = self.expr(part);
                                self.interpolated_part(part, &part_type);
                            }
                            _ => {}
                        }
                    }
                }
                Str
            }
            Op::String(_) => Str,
            Op::Undef => Undef,
            Op::Bool(_) => Bool,
            Op::Read("$^O") => Str,
            Op::Read("$]") => Num,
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
                if op == "isa" {
                    self.scalar(a);
                    if b.kind() != "bareword" {
                        self.scalar(b);
                    }
                    return Bool;
                }
                // The grammar cannot see imported prototypes. With a known
                // required argument, f +EXPR passes EXPR to f. Explicit
                // parentheses, constants and zero-argument calls stay binary.
                if op == "+" && a.kind() == "bareword" && self.requires_argument(a.text()) {
                    return self.call(n, Some((a.text(), &[b])));
                }
                if op == "-"
                    && a.kind() == "bareword"
                    && b.kind() == "autoquoted_bareword"
                    && self.imports.contains_key(a.text())
                {
                    return self.call(n, Some((a.text(), &[b])));
                }
                if matches!(op, "=~" | "!~") && b.kind() == "transliteration_expression" {
                    self.scalar(a);
                    let result = self.transliterate(b, Some(a));
                    return if op == "!~" { Bool } else { result };
                }
                // An object may acquire optional attributes after blessing.
                // A fallback probes one such slot. Declared storage still
                // checks field names, as do direct reads and plain records.
                let left = if matches!(op, "//" | "||")
                    && a.kind() == "hash_element_expression"
                    && a.first().is_some_and(|base| self.instance(base).is_some())
                {
                    self.probe_element(a)
                } else {
                    self.scalar(a)
                };
                if matches!(op, "=~" | "!~")
                    && matches!(b.kind(), "match_regexp" | "substitution_regexp")
                {
                    self.text_operand(a, &left, index::TextUse::Pattern);
                }
                if op == "=~" && b.kind() == "substitution_regexp" && !b.text().ends_with('r') {
                    let key = self.program.binding(a);
                    let decimal = self
                        .env
                        .get(&key)
                        .is_some_and(|s| s.relation == Relation::DecimalPart)
                        && matches!(b.text(), r"s/^\+//" | r"s/^\-//" | r"s/^\./0./");
                    if let Some(slot) = self.env.get(&key) {
                        self.body.flow.record_store(slot.def.start, &Str);
                    }
                    self.forget(&key);
                    self.body.flow.facts.invalidate(a.text());
                    if decimal && let Some(slot) = self.env.get_mut(&key) {
                        slot.relation = Relation::DecimalPart;
                        slot.numeric = true;
                    }
                }
                if left == Never {
                    return Never;
                }
                // require either throws or succeeds with a true result.
                if a.kind() == "require_expression" && matches!(op, "&&" | "and") {
                    let pkg = a
                        .first()
                        .filter(|v| v.kind() == "bareword")
                        .map(|v| v.text().to_owned());
                    let prior = std::mem::replace(&mut self.body.tests.required_package, pkg);
                    let result = self.scalar(b);
                    self.body.tests.required_package = prior;
                    return result;
                }
                let short = matches!(op, "&&" | "and" | "||" | "or" | "//");
                self.body.params.past_decision |= short;
                let old = short.then(|| (self.env.clone(), self.body.flow.facts.clone()));
                if short && op != "//" {
                    self.refine(a, matches!(op, "&&" | "and"))
                }
                // A numeric use selected by another argument's literal
                // tag must not impose a numeric type on every other tag.
                let prior = self.body.tests.conditional_input.clone();
                if matches!(op, "&&" | "and")
                    && let Some(tag) = self.input_tag(a)
                {
                    self.body.tests.conditional_input = Some(tag);
                }
                let right = if short && b.text() == "()" {
                    Undef
                } else {
                    self.scalar(b)
                };
                self.body.tests.conditional_input = prior;
                if op == "//" && right == Never && self.contracted_container(a) {
                    self.body.values.record_results.insert(n.id());
                }
                if right == Never
                    && matches!(op, "&&" | "and")
                    && matches!(
                        self.standard_input(a),
                        Some(crate::stdlib::Evaluation::Insert { front: false, .. })
                    )
                    && a.field("arguments").is_some_and(|v| {
                        v.list().iter().skip(1).any(|x| {
                            matches!(
                                x.without_hashref_plus().kind(),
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
                if let Some((old, facts)) = old {
                    let rhs_facts = std::mem::replace(&mut self.body.flow.facts, facts);
                    let rhs = std::mem::replace(&mut self.env, old.clone());
                    if op != "//" {
                        self.refine(a, matches!(op, "||" | "or"));
                    }
                    let skipped = std::mem::take(&mut self.env);
                    if op != "//" && right != Never {
                        self.body
                            .flow
                            .facts
                            .join_arm(rhs_facts.clone(), &left, &right);
                        self.merge(old, skipped, rhs.clone(), &left, &right);
                        self.remember_right(n.id(), rhs, rhs_facts);
                    } else {
                        self.body.flow.facts.join_arm(rhs_facts, &left, &right);
                        self.merge(old, skipped, rhs, &left, &right);
                    }
                } else if right == Never {
                    return Never;
                }
                self.binary(n, op, left, right)
            }
            Op::Unary(op) => {
                let t = args.first().map_or(Unknown, |e| {
                    if matches!(op, "!" | "not") && e.kind() == "hash_element_expression" {
                        self.probe_element(*e)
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
                let t = match val {
                    Some(e) => self.result(e),
                    None if self.body.result.contextual => builtins::contexts(Undef, Tuple(vec![])),
                    None => Undef,
                };
                self.check_result(val, n, &t, true);
                Never
            }
            Op::Source => self.source_expr(n),
        }
    }

    fn transliterate(&mut self, n: Expr<'_>, target: Option<Expr<'_>>) -> Ty {
        if n.child("transliteration_modifiers")
            .is_some_and(|m| m.text().contains('r'))
        {
            return Str;
        }
        let key = target.map_or_else(|| Binding::Named("$_".into()), |v| self.program.binding(v));
        self.edit_string(n, key);
        Int
    }
    fn source_expr(&mut self, n: Expr<'_>) -> Ty {
        let first = || n.first();
        if n.kind() == "localization_expression"
            && let Some(ty) = self.local_scalars(n, None)
        {
            return ty;
        }
        match n.kind() {
            "stub_expression" if n.text() == "()" => Tuple(vec![]),
            "anonymous_subroutine_expression" => self.closure(n, &[]),
            "subroutine_declaration_statement" => {
                // Nested declarations do not execute in the enclosing body.
                let sig = self.closure(n, &[]);
                if let Some(name) = n.field("name") {
                    self.symbol(
                        name,
                        sig,
                        Location {
                            file: self.path.into(),
                            span: name.span(),
                        },
                        true,
                    );
                }
                Void
            }
            "scalar_deref_expression" => self.dereference(n.first()),
            "quoted_word_list" => Tuple(n.get("content").split_whitespace().map(|_| Str).collect()),
            "hash" => self.read(n),
            "arraylen" | "arraylen_deref_expression" => self.last_index(n),
            "readline_expression" => self.readline(n),
            "heredoc_token" => Str,
            "command_string" | "command_heredoc_token" => {
                self.observe(n, "command output", &Effects::label("IO"));
                builtins::contexts(Str.nullable(), Str.array())
            }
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
            "transliteration_expression" => self.transliterate(n, None),
            "require_expression"
                if n.first().is_some_and(|m| {
                    m.kind() == "bareword" || crate::extension::literal(m).is_some()
                }) =>
            {
                // Loading runs arbitrary module code, even for literal paths.
                self.observe(n, "require", &Effects::label("IO"));
                self.observe(n, "require", &Effects::label("Exn"));
                self.unknown_effect();
                Bool
            }
            "require_version_expression" => {
                self.observe(n, "Perl version", &Effects::label("Exn"));
                Bool
            }
            "refgen_expression"
                if first().is_some_and(|x| {
                    matches!(
                        x.without_hashref_plus().kind(),
                        "hash_element_expression"
                            | "array_element_expression"
                            | "anonymous_array_expression"
                            | "anonymous_hash_expression"
                            | "string_literal"
                            | "number"
                    )
                }) =>
            {
                let target = first().unwrap();
                let value = self.expr(target);
                // A scalar reference would grant write access to the slot.
                self.check_slot_write(target);
                ScalarRef(Box::new(value))
            }
            "refgen_expression"
                if first().is_some_and(|x| x.kind() == "interpolated_string_literal") =>
            {
                ScalarRef(Box::new(Str))
            }
            "refgen_expression"
                if first().is_some_and(|x| {
                    x.kind() == "variable_declaration"
                        && x.field("variable").is_some_and(|v| v.kind() == "scalar")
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
                    // A lexical array can lose every element fact at a
                    // branch or escape. Its reference is still an array.
                    Unknown if aggregate_base(v).id() == v.id() => Unknown.array(),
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
                    let mut sig = f.sig.clone();
                    // Taking a reference preserves a traditional sub's open @_.
                    sig.implicit_args |= f.variadic && f.parameters.is_empty() && !f.annotated;
                    let t = Fn(Box::new(sig));
                    self.symbol(name, t.clone(), f.def.clone(), false);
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
            "loopex_expression" => {
                if let Some(site) = n.loop_target()
                    && let Some((_, exits)) = self
                        .body
                        .flow
                        .loop_exits
                        .iter_mut()
                        .rev()
                        .find(|(id, _)| *id == site)
                {
                    exits.push(self.env.clone());
                    Never
                } else {
                    self.unknown_effect();
                    self.out
                        .emit(n.span(), "Unchecked", "cannot resolve loop target");
                    Unknown
                }
            }
            "preinc_expression" | "postinc_expression" => self.increment(n),
            "eval_expression" if n.child("block").is_some() => {
                self.scoped_block(n, n.child("block").unwrap(), true)
            }
            "caught_callback_expression" => {
                let (Some(body), Some(handler)) = (
                    n.field("left").and_then(|x| x.child("block")),
                    n.field("right").and_then(|x| x.child("block")),
                ) else {
                    return Unknown;
                };
                let success = self.imported_callback(body);
                let caught = self.imported_callback(handler);
                success.join(caught)
            }
            "do_expression" if n.text().starts_with("try") && n.child("block").is_some() => {
                self.imported_callback(n.child("block").unwrap()).nullable()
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
                    self.unknown_effect();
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
    // A literal hash and a reference to a lexical hash expose the same
    // known fields. Still visit every expression when a key is dynamic.
    fn record(&mut self, items: Vec<Expr<'_>>) -> Ty {
        let items = self.expand_unary_tail(&items).unwrap_or(items);
        let mut fields = crate::types::Fields::new();
        let mut items = items.as_slice();
        let mut tail = None;
        if let Some((head, rest)) = items.split_first()
            && head.kind() == "hash"
            && head.text().starts_with("%$")
        {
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
        let mut known = items.len().is_multiple_of(2);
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
}
impl Check<'_> {
    fn input_tag(&self, test: Expr<'_>) -> Option<index::Tag> {
        let mut terms = vec![test];
        let mut input = None;
        let mut values = vec![];
        while let Some(n) = terms.pop() {
            if n.kind() == "parenthesized_expression" {
                terms.push(n.first()?);
                continue;
            }
            match n.get("operator") {
                "or" | "||" => {
                    terms.push(n.field("right")?);
                    terms.push(n.field("left")?);
                }
                "eq" => {
                    let id = self.id_of(n.field("left")?)?;
                    if self.body.flow.stores.contains(&id) {
                        return None;
                    }
                    let i = *self.body.params.positions.get(&id)?;
                    if input.replace(i).is_some_and(|old| old != i) {
                        return None;
                    }
                    values.push(crate::extension::literal(n.field("right")?)?.to_owned());
                }
                _ => return None,
            }
        }
        Some(index::Tag {
            input: input?,
            values,
        })
    }
}

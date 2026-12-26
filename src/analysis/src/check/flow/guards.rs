use super::*;
impl Check<'_> {
    pub(in crate::check) fn decision<'a>(&self, n: Expr<'a>) -> Option<(Expr<'a>, Ty, String)> {
        if n.get("function") != "decide" {
            return None;
        }
        let pred = n.field("arguments")?;
        let Static(s) = &self.names.get(pred.get("function"))?.body else {
            return None;
        };
        let crate::types::Static::Predicate(domain, body) = s.as_ref() else {
            return None;
        };
        let arg = pred.field("arguments")?;
        if arg.kind() == "list_expression" {
            return None;
        }
        Some((arg, domain.clone(), body.clone()))
    }
    // A successful child status proves a scalar capture produced text,
    // including the empty string. Never reuse $? across another statement.
    fn successful_capture(&self, test: Expr<'_>, truth: bool) -> Option<Binding> {
        match (test.get("operator"), truth) {
            ("==", true) | ("!=", false)
                if matches!(
                    (test.get("left"), test.get("right")),
                    ("$?", "0") | ("0", "$?")
                ) => {}
            ("!", true) if test.first()?.text() == "$?" => {}
            ("", false) if test.text() == "$?" => {}
            _ => return None,
        }
        let mut capture = test.preceding_expression()?;
        if matches!(capture.get("function"), "chomp" | "chop")
            && self.lookup(capture.get("function")).is_none()
            && !self.imports.contains_key(capture.get("function"))
        {
            let args = self.program.instruction(capture);
            let [only] = args.inputs.as_slice() else {
                return None;
            };
            capture = *only;
        }
        if capture.get("operator") != "="
            || !matches!(
                capture.field("right")?.kind(),
                "command_string" | "command_heredoc_token"
            )
        {
            return None;
        }
        let lhs = capture.field("left")?;
        let var = lhs.field("variable").unwrap_or(lhs);
        (var.kind() == "scalar").then(|| self.program.binding(var))
    }

    // List assignment tests the count, not the truth of the key or value.
    // Consume only evidence from this call. Re-evaluating each advances it.
    fn refine_each(&mut self, call: Expr<'_>, vars: &[Expr<'_>]) {
        let Some(&defined) = self.body.tests.each_value_defined.get(&call.span().start) else {
            return;
        };
        for (i, &var) in vars.iter().take(2).enumerate() {
            if var.kind() == "undef_expression" {
                continue;
            }
            if var.kind() != "scalar" || (i == 1 && !defined) {
                break;
            }
            let key = self.program.binding(var);
            // A subsequent slot can overwrite an earlier binding, even with undef.
            if vars[i + 1..]
                .iter()
                .any(|v| self.program.binding(*v) == key)
            {
                continue;
            }
            if let Some(slot) = self.env.get_mut(&key) {
                slot.current = slot.current.defined();
                if i == 0 && slot.current == Str {
                    slot.relation = Relation::HashKey;
                }
            }
        }
    }
    pub(in crate::check) fn refine(&mut self, cond: Expr<'_>, truth: bool) {
        self.refine_instance(cond, truth);
        if let Some(key) = self.successful_capture(cond, truth)
            && let Some(slot) = self.env.get_mut(&key)
        {
            slot.current = slot.current.defined();
        }
        if truth
            && matches!(cond.get("function"), "open" | "opendir" | "sysopen")
            && let Some(var) = cond
                .field("arguments")
                .and_then(|a| a.list().first().and_then(|v| v.field("variable")))
            && let Some(slot) = self.env.get_mut(&self.program.binding(var))
        {
            slot.current = slot.current.defined();
        }
        if truth {
            self.class_guard(cond);
            self.guard_field(cond);
        }
        if truth
            && self.body.tests.numeric_tests.contains(&cond.span().start)
            && let Some(slot) = self.env.get_mut(&self.program.binding(cond))
        {
            slot.numeric = true;
        }
        // Round-trip numeric coercion is evidence only on the equal edge.
        if truth
            && cond.get("operator") == "eq"
            && let Some(l) = cond.field("left")
            && l.get("operator") == "+"
            && l.get("left") == "0"
            && l.get("right") == cond.get("right")
            && let Some(value) = cond.field("right").filter(|n| n.kind() == "scalar")
            && let Some(slot) = self.env.get_mut(&self.program.binding(value))
        {
            slot.numeric = true;
        }
        // A capture or a callee may return no text. Consume conditional
        // numeric evidence only after excluding the empty string.
        if matches!((cond.get("operator"), truth), ("eq", false) | ("ne", true))
            && let Some(left) = cond.field("left")
            && let Some(right) = cond.field("right")
        {
            for (var, text) in [(left, right), (right, left)] {
                if var.kind() == "scalar"
                    && crate::extension::literal(text) == Some("")
                    && let Some(slot) = self.env.get_mut(&self.program.binding(var))
                    && slot.relation == Relation::NumericIfNonempty
                {
                    slot.numeric = true;
                    slot.current = slot.current.defined();
                }
            }
        }
        self.capture_guard(cond, truth);
        self.length_guard(cond, truth);
        self.reference_guard(cond, truth);
        if matches!((cond.get("operator"), truth), ("=~", true) | ("!~", false))
            && let (Some(input), Some(pattern)) = (
                cond.field("left").filter(|x| x.kind() == "scalar"),
                cond.field("right").filter(|x| x.kind() == "match_regexp"),
            )
        {
            if captures::integer_guard(pattern)
                && let Some(slot) = self.env.get_mut(&self.program.binding(input))
            {
                if self.body.params.positions.contains_key(&slot.def.start) {
                    self.out
                        .guarded_uses
                        .entry(slot.def.start)
                        .or_default()
                        .insert("signed decimal".into());
                }
                slot.numeric = true;
                slot.current = match &slot.current {
                    Unknown | Any => Num.join(Str),
                    Union(arms) => arms
                        .iter()
                        .filter(|t| matches!(t, Int | Num | Str | Bool))
                        .cloned()
                        .fold(Never, Ty::join),
                    t => t.defined(),
                };
            }
            let lit = pattern.get("content");
            if (matches!(lit, r"\t" | r"\n" | r"\r")
                || !lit.is_empty()
                    && lit
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || " ,:;-_".contains(c)))
                && pattern.text() == format!("/{lit}/")
                && let Some(s) = self.env.get_mut(&self.program.binding(input))
            {
                s.shape = Some(std::sync::Arc::new(relations::Shape::Contains(
                    lit.to_owned(),
                )));
            }
        }
        if (cond.get("operator") == "==" && !truth || cond.get("operator") == "!=" && truth)
            && cond.get("right") == "0"
            && let Some(left) = cond
                .field("left")
                .filter(|e| e.kind() == "hash_element_expression")
            && let Some(slot) = left
                .first()
                .and_then(|base| self.env.get_mut(&self.program.binding(base)))
            && let (Some(relations::Shape::Zero(flag, dep)), Record(fields)) =
                (slot.shape.as_deref(), &mut slot.current)
            && left.get("key") == flag
            && let Some((t, _)) = fields.get_mut(dep)
        {
            *t = t.defined();
        }
        if truth && cond.kind() == "array_element_expression" {
            self.assume_element(cond, true)
        }
        if truth && cond.kind() == "hash_element_expression" {
            self.assume_key(cond, true);
            if let (Some(base), Some(key)) = (
                cond.first(),
                cond.field("key").and_then(crate::extension::literal),
            ) {
                let binding = self.element_binding(cond, base);
                let inferred = self.binding_bound(&binding).is_none();
                if let Some(slot) = self.env.get_mut(&binding)
                    && let Record(fields) = &mut slot.current
                {
                    if let Some((ty, opt)) = fields.get_mut(key) {
                        *ty = ty.defined();
                        *opt = false;
                    } else if inferred {
                        // A missing field cannot be true on this edge.
                        fields.insert(key.into(), (Never, false));
                    }
                }
            }
        }
        if truth {
            self.apply_guard(cond);
            if matches!(cond.text(), "-e _" | "-f _" | "-r _" | "-d _") {
                self.body.flow.facts.stat_cache = true;
            }
            if cond.get("operator") == "=~"
                && cond
                    .field("right")
                    .is_some_and(|r| r.get("content").starts_with(r"^(\d+)\.(\d+)"))
            {
                self.body
                    .flow
                    .facts
                    .version_sources
                    .insert(cond.get("left").into());
            }
            if cond.kind() == "array"
                && let Some(slot) = self.env.get_mut(&self.program.binding(cond))
            {
                slot.require_length(1);
            }
            if let Some((arg, domain, p)) = self.decision(cond) {
                if let Some(slot) = self.env.get_mut(&self.program.binding(arg))
                    && domain.accepts(&slot.current) == Verdict::Ok
                {
                    slot.current = Constraint(Box::new(domain), p)
                }
                return;
            }
        }
        if !truth
            && cond.get("operator") == "eq"
            && cond
                .field("right")
                .and_then(crate::extension::literal)
                .is_some()
            && let Some(slot) = cond
                .field("left")
                .and_then(|v| self.env.get_mut(&self.program.binding(v)))
            && self
                .body
                .params
                .positions
                .get(&slot.def.start)
                .is_some_and(|i| self.body.params.text_cases.contains(i))
            && slot.current == Num.join(Str)
        {
            slot.current = Num;
        }
        if cond.kind() == "parenthesized_expression" {
            if let Some(test) = cond.first() {
                self.refine(test, truth);
            }
            return;
        }
        if cond.kind() == "assignment_expression" && truth {
            if let Some(lhs) = cond.field("left") {
                let vars = match lhs.kind() {
                    "variable_declaration" if lhs.field("variable").is_none() => lhs.children(),
                    "parenthesized_expression" => lhs.list(),
                    _ => vec![],
                };
                if let Some(rhs) = cond.field("right")
                    && matches!(self.program.instruction(rhs).op, Op::Builtin("each"))
                {
                    self.refine_each(rhs, &vars);
                }
                if let Some(groups) = cond.field("right").and_then(captures::groups) {
                    for (v, group) in vars.into_iter().zip(groups) {
                        if v.kind() != "scalar" {
                            break;
                        }
                        if let Some(slot) = self.env.get_mut(&self.program.binding(v)) {
                            if group.current == Str {
                                slot.current = slot.current.defined();
                            }
                            slot.numeric = group.numeric;
                        }
                    }
                }
                let var = lhs.field("variable").unwrap_or(lhs);
                if var.kind() == "array"
                    && cond.field("right").is_some_and(|r| {
                        matches!(
                            self.program.instruction(r).op,
                            Op::Builtin("stat" | "lstat") | Op::Call("stat" | "lstat")
                        )
                    })
                    && let Some(s) = self.env.get_mut(&self.program.binding(var))
                {
                    s.current = Tuple(vec![Int; 13]);
                }
                if let Some(s) = self.env.get_mut(&self.program.binding(var)) {
                    s.current = s.current.defined();
                }
            }
            return;
        }
        if ((truth && matches!(cond.get("operator"), "and" | "&&"))
            || (!truth && matches!(cond.get("operator"), "or" | "||")))
            && let (Some(left), Some(right)) = (cond.field("left"), cond.field("right"))
        {
            self.refine(left, truth);
            self.refine(right, truth);
            return;
        }
        if truth
            && matches!(
                self.external(cond.get("function")),
                Some(external::Behavior::NumericGuard)
            )
            && let Some(arg) = cond.field("arguments").filter(|x| x.kind() == "scalar")
            && let Some(slot) = self.env.get_mut(&self.program.binding(arg))
        {
            slot.numeric = true;
            slot.current = slot.current.defined();
        }
        let ir = self.program.instruction(cond);
        let (var, present) = match ir.op {
            Op::Builtin(op @ ("defined" | "exists"))
                if ir
                    .inputs
                    .first()
                    .is_some_and(|x| x.kind() == "hash_element_expression") =>
            {
                let field = ir.inputs[0];
                if truth {
                    self.assume_key(field, op == "defined");
                }
                if let Some(base) = field.first() {
                    let binding = self.element_binding(field, base);
                    if let Some(slot) = self.env.get_mut(&binding)
                        && let Record(fs) | Open(fs, _) = &mut slot.current
                        && let Some((v, opt)) =
                            fs.get_mut(field.get("key").trim_matches(['\'', '"']))
                    {
                        if truth {
                            *opt = false;
                            if op == "defined" {
                                *v = v.defined()
                            }
                        } else if op == "defined" {
                            *v = Undef
                        }
                    }
                }
                return;
            }
            Op::Builtin("defined" | "exists")
                if truth
                    && ir
                        .inputs
                        .first()
                        .is_some_and(|x| x.kind() == "array_element_expression") =>
            {
                self.assume_element(ir.inputs[0], matches!(ir.op, Op::Builtin("defined")));
                return;
            }
            Op::Builtin("defined") => (ir.inputs.first().copied(), truth),
            Op::Read(_) if truth => (Some(cond), true),
            Op::Unary("!" | "not") => {
                if let Some(arg) = ir.inputs.first() {
                    self.refine(*arg, !truth)
                }
                return;
            }
            _ => return,
        };
        let var = var.map(|v| {
            let inner = if v.kind() == "parenthesized_expression" {
                v.first().unwrap_or(v)
            } else {
                v
            };
            if inner.kind() == "assignment_expression" {
                inner
                    .field("left")
                    .map(|l| l.field("variable").unwrap_or(l))
                    .unwrap_or(inner)
            } else {
                inner
            }
        });
        if present
            && let Some(test) = var.filter(|x| x.kind() == "scalar")
            && let Some(id) = self.id_of(test)
        {
            for slot in self.env.values_mut() {
                if slot.witnesses.as_ref().is_some_and(|ids| ids.contains(&id)) {
                    slot.current = slot.current.defined();
                }
            }
        }
        if let Some(slot) = var.and_then(|x| self.env.get_mut(&self.program.binding(x))) {
            slot.current = if present {
                slot.current.defined()
            } else {
                Undef
            }
        }
    }
}

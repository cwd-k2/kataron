use super::*;
impl Check<'_> {
    pub(super) fn initializes_outer(&self, stmt: Expr<'_>) -> bool {
        match stmt.kind() {
            "expression_statement"
            | "block"
            | "conditional_statement"
            | "else_clause"
            | "elsif_clause" => stmt.children().iter().any(|n| self.initializes_outer(*n)),
            "assignment_expression" => stmt
                .field("left")
                .is_some_and(|l| self.env.contains_key(&self.program.binding(l))),
            _ => false,
        }
    }
    pub(super) fn block(&mut self, n: Expr<'_>, tail: bool) -> Ty {
        let saved = self.env.clone();
        let block = self.program.instruction(n);
        let stmts = &block.inputs;
        let mut ty = Undef;
        for (i, stmt) in stmts.iter().enumerate() {
            let last = tail && i + 1 == stmts.len();
            if matches!(
                self.program.instruction(*stmt).op,
                Op::Branch {
                    statement: true,
                    ..
                }
            ) {
                ty = self.branch(*stmt, last)
            } else {
                let expr = *stmt;
                ty = if last {
                    self.result(expr)
                } else {
                    self.expr(expr)
                };
                if last && ty != Never {
                    self.check_result(Some(expr), expr, &ty, false)
                }
            }
            if ty == Never {
                break;
            }
        }
        if tail && stmts.is_empty() {
            self.check_result(None, n, &Undef, false)
        }
        self.restore_locals(saved);
        ty
    }
    pub(super) fn restore_locals(&mut self, saved: Env) {
        // Discard inner declarations while keeping writes to visible outer slots.
        self.env = saved
            .into_iter()
            .map(|(k, old)| {
                let slot = self
                    .env
                    .get(&k)
                    .filter(|v| v.def == old.def)
                    .cloned()
                    .unwrap_or(old);
                (k, slot)
            })
            .collect();
    }
    pub(super) fn check_result(
        &mut self,
        expr: Option<Expr<'_>>,
        at: Expr<'_>,
        ty: &Ty,
        explicit: bool,
    ) {
        self.body.returns.push(ty.clone());
        let Some(expected) = self.body.expected.clone() else {
            return;
        };
        if expected == Void {
            if explicit && expr.is_some() {
                self.out.emit(
                    at.span(),
                    "VoidReturn",
                    "a Void function cannot explicitly return a value",
                )
            }
            return;
        }
        if *ty == Never {
            return;
        }
        if let (Tuple(_), Some(n)) = (&expected, expr) {
            self.check_arg(n, &expected, ty, "return");
            return;
        }
        match expr {
            None => self.out.emit(
                at.span(),
                "ResultCount",
                "empty return in list context; use return undef for one missing value",
            ),
            Some(n) if n.list().len() != 1 => self.out.emit(
                n.span(),
                "ResultCount",
                "expected exactly one result in list context",
            ),
            Some(n)
                if matches!(
                    n.kind(),
                    "array" | "hash" | "array_deref_expression" | "map_grep_expression"
                ) =>
            {
                self.out.emit(
                    n.span(),
                    "Unchecked",
                    "list result has unknown length; use scalar or an array reference",
                )
            }
            Some(n) => self.check_arg(n, &expected, ty, "return"),
        }
    }
    pub(super) fn decision<'a>(&self, n: Expr<'a>) -> Option<(Expr<'a>, Ty, String)> {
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
    pub(super) fn refine(&mut self, cond: Expr<'_>, truth: bool) {
        if matches!((cond.get("operator"), truth), ("=~", true) | ("!~", false)) {
            if let (Some(input), Some(pattern)) = (
                cond.field("left").filter(|x| x.kind() == "scalar"),
                cond.field("right").filter(|x| x.kind() == "match_regexp"),
            ) {
                let lit = pattern.get("content");
                if (matches!(lit, r"\t" | r"\n" | r"\r")
                    || !lit.is_empty()
                        && lit
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || " ,:;-_".contains(c)))
                    && pattern.text() == format!("/{lit}/")
                {
                    if let Some(s) = self.env.get_mut(&self.program.binding(input)) {
                        s.shape = Some(std::sync::Arc::new(relations::Shape::Contains(
                            lit.to_owned(),
                        )));
                    }
                }
            }
        }
        if (cond.get("operator") == "==" && !truth || cond.get("operator") == "!=" && truth)
            && cond.get("right") == "0"
        {
            if let Some(left) = cond
                .field("left")
                .filter(|e| e.kind() == "hash_element_expression")
            {
                if let Some(slot) = left
                    .first()
                    .and_then(|base| self.env.get_mut(&self.program.binding(base)))
                {
                    if let (Some(relations::Shape::Zero(flag, dep)), Record(fields)) =
                        (slot.shape.as_deref(), &mut slot.current)
                    {
                        if left.get("key") == flag {
                            if let Some((t, _)) = fields.get_mut(dep) {
                                *t = t.defined();
                            }
                        }
                    }
                }
            }
        }
        if truth && cond.kind() == "array_element_expression" {
            self.assume_element(cond, true)
        }
        if truth && cond.kind() == "hash_element_expression" {
            if let (Some(base), Some(key)) = (
                cond.first(),
                cond.field("key").and_then(crate::extension::literal),
            ) {
                let binding = self.element_binding(cond, base);
                let inferred = self.binding_bound(&binding).is_none();
                if let Some(slot) = self.env.get_mut(&binding) {
                    if let Record(fields) = &mut slot.current {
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
        }
        if truth {
            self.apply_guard(cond);
            if matches!(cond.text(), "-e _" | "-f _" | "-r _" | "-d _") {
                self.body.facts.stat_cache = true;
            }
            if cond.get("operator") == "=~"
                && cond
                    .field("right")
                    .is_some_and(|r| r.get("content").starts_with(r"^(\d+)\.(\d+)"))
            {
                self.body
                    .facts
                    .version_sources
                    .insert(cond.get("left").into());
            }
            if cond.kind() == "array" {
                if let Some(slot) = self.env.get_mut(&self.program.binding(cond)) {
                    slot.relation = Relation::Nonempty;
                }
            }
            if let Some((arg, domain, p)) = self.decision(cond) {
                if let Some(slot) = self.env.get_mut(&self.program.binding(arg)) {
                    if domain.accepts(&slot.current) == Verdict::Ok {
                        slot.current = Constraint(Box::new(domain), p)
                    }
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
        {
            if let Some(slot) = cond
                .field("left")
                .and_then(|v| self.env.get_mut(&self.program.binding(v)))
            {
                if self
                    .body
                    .inputs
                    .get(&slot.def.start)
                    .is_some_and(|i| self.body.text_cases.contains(i))
                    && slot.current == Num.join(Str)
                {
                    slot.current = Num;
                }
            }
        }
        if cond.kind() == "parenthesized_expression" {
            if let Some(test) = cond.first() {
                self.refine(test, truth);
            }
            return;
        }
        if cond.kind() == "assignment_expression" && truth {
            if let Some(lhs) = cond.field("left") {
                if cond
                    .field("right")
                    .is_some_and(|r| matches!(self.program.instruction(r).op, Op::Builtin("each")))
                {
                    if let Some(slot) = lhs
                        .first()
                        .and_then(|k| self.env.get_mut(&self.program.binding(k)))
                    {
                        slot.current = slot.current.defined();
                        slot.relation = Relation::HashKey;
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
                {
                    if let Some(s) = self.env.get_mut(&self.program.binding(var)) {
                        s.current = Tuple(vec![Int; 13]);
                    }
                }
                if let Some(s) = self.env.get_mut(&self.program.binding(var)) {
                    s.current = s.current.defined();
                }
            }
            return;
        }
        if (truth && matches!(cond.get("operator"), "and" | "&&"))
            || (!truth && matches!(cond.get("operator"), "or" | "||"))
        {
            if let (Some(left), Some(right)) = (cond.field("left"), cond.field("right")) {
                self.refine(left, truth);
                self.refine(right, truth);
                return;
            }
        }
        if truth
            && matches!(
                self.external(cond.get("function")),
                Some(external::Behavior::NumericGuard)
            )
        {
            if let Some(arg) = cond.field("arguments").filter(|x| x.kind() == "scalar") {
                if let Some(slot) = self.env.get_mut(&self.program.binding(arg)) {
                    slot.numeric = true;
                    slot.current = slot.current.defined();
                }
            }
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
                if let Some(base) = field.first() {
                    let binding = self.element_binding(field, base);
                    if let Some(slot) = self.env.get_mut(&binding) {
                        if let Record(fs) | Open(fs, _) = &mut slot.current {
                            if let Some((v, opt)) =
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
        if let Some(slot) = var.and_then(|x| self.env.get_mut(&self.program.binding(x))) {
            slot.current = if present {
                slot.current.defined()
            } else {
                Undef
            }
        }
    }
    pub(super) fn merge(&mut self, base: Env, a: Env, b: Env, ta: &Ty, tb: &Ty) {
        self.env = base;
        for (k, slot) in &mut self.env {
            // A returning arm contributes no facts to the continuation.
            let mut first = true;
            for (env, ret) in [(&a, ta), (&b, tb)] {
                if *ret != Never {
                    if let Some(other) = env.get(k) {
                        if first && slot.def == other.def {
                            slot.shape = other.shape.clone();
                            slot.relation = other.relation;
                        }
                        first = false;
                        if slot.shape != other.shape {
                            slot.shape = None;
                        }
                        slot.numeric &= other.numeric || matches!(&other.current, Int | Num);
                        if slot.current == Undef && other.relation == Relation::Accumulator {
                            slot.numeric = true;
                        }
                        if slot.relation != other.relation {
                            slot.relation = Relation::None;
                        }
                        slot.origins.extend(&other.origins)
                    }
                }
            }
            let get = |env: &Env| {
                env.get(k)
                    .filter(|s| s.def == slot.def)
                    .unwrap_or(slot)
                    .current
                    .clone()
            };
            let (a, b) = (get(&a), get(&b));
            slot.current = if *ta == Never {
                b
            } else if *tb == Never {
                a
            } else if let (Array(x), Array(y)) = (&a, &b) {
                x.as_ref().clone().join(*y.clone()).array()
            } else if matches!(slot.current, Record(_) | Open(..))
                && matches!(a, Record(_) | Open(..))
                && matches!(b, Record(_) | Open(..))
            {
                // Presence and definedness from one arm expire at the join.
                // Keep a changed shape when both branches agree on it.
                if a == b {
                    a
                } else if let (Record(mut fields), Record(other)) = (a, b) {
                    for (k, (value, opt)) in &mut fields {
                        if let Some((t, optional)) = other.get(k) {
                            *value = value.clone().join(t.clone());
                            *opt |= optional;
                        } else {
                            *opt = true;
                        }
                    }
                    for (k, (t, _)) in other {
                        fields.entry(k).or_insert((t, true));
                    }
                    Record(fields)
                } else {
                    slot.current.clone()
                }
            } else {
                a.join(b)
            };
        }
    }
    pub(super) fn branch(&mut self, n: Expr<'_>, tail: bool) -> Ty {
        let branch = self.program.instruction(n);
        let &[cond, yes, ref rest @ ..] = branch.inputs.as_slice() else {
            return Unknown;
        };
        if branch.op == Op::Select
            && matches!(cond.text(), "wantarray" | "wantarray()")
            && rest.len() == 1
        {
            let prior = self.env.clone();
            let list = self.list_value(yes);
            let left = std::mem::replace(&mut self.env, prior.clone());
            let scalar = self.scalar(rest[0]);
            self.merge(prior, left, self.env.clone(), &list, &scalar);
            return Context(Box::new(scalar), Box::new(list));
        }
        let inverted = matches!(branch.op, Op::Branch { inverted: true, .. });
        self.expr(cond);
        let base = self.env.clone();
        let initial = self.body.facts.clone();
        self.body.facts.add(cond.text(), !inverted);
        self.refine(cond, !inverted);
        let prior_returns = self.body.returns.len();
        let a = self.arm(yes, tail);
        if inverted
            && matches!(cond.text(), "wantarray" | "wantarray()")
            && yes.kind() == "return_expression"
            && self.body.expected.is_none()
            && self.body.returns.len() == prior_returns + 1
        {
            let value = self.body.returns.pop().unwrap();
            self.body.scalar_exit = Some(self.body.scalar_exit.take().unwrap_or(Never).join(value));
        }
        let left = std::mem::replace(&mut self.env, base.clone());
        let mut left_facts = std::mem::replace(&mut self.body.facts, initial);
        self.body.facts.add(cond.text(), inverted);
        self.refine(cond, inverted);
        let b = if let Some(no) = rest.first() {
            self.arm(*no, tail)
        } else {
            if tail {
                self.check_result(None, n, &Undef, false)
            }
            Undef
        };
        if a != Never {
            if b != Never {
                left_facts.common(&self.body.facts)
            }
            self.body.facts = left_facts;
        }
        self.merge(base, left, self.env.clone(), &a, &b);
        if rest.is_empty() && !inverted {
            self.guarded_write(cond, yes, &a);
        }
        a.join(b)
    }

    fn arm(&mut self, n: Expr<'_>, tail: bool) -> Ty {
        match self.program.instruction(n).op {
            Op::Block => self.block(n, tail),
            Op::Branch {
                statement: true, ..
            } => self.branch(n, tail),
            _ => self.expr(n),
        }
    }
}

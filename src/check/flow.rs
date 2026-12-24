use super::*;
impl Check<'_> {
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
        ty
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
        if truth {
            if let Some((arg, domain, p)) = self.decision(cond) {
                if let Some(slot) = self.env.get_mut(&self.program.binding(arg)) {
                    if domain.accepts(&slot.current) == Verdict::Ok {
                        slot.current = Constraint(Box::new(domain), p)
                    }
                }
                return;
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
            for (env, ret) in [(&a, ta), (&b, tb)] {
                if *ret != Never {
                    if let Some(other) = env.get(k) {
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
            } else if matches!(slot.current, Record(_) | Open(..))
                && matches!(a, Record(_) | Open(..))
                && matches!(b, Record(_) | Open(..))
            {
                // Presence and definedness from one arm expire at the join.
                // Keep a changed shape when both branches agree on it.
                if a == b { a } else { slot.current.clone() }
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
        let a = self.arm(yes, tail);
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

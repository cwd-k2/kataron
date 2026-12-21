use super::*;
impl Check<'_> {
    pub(super) fn block(&mut self, n: Expr<'_>, tail: bool) -> Ty {
        let saved = self.env.clone();
        let stmts: Vec<_> = n
            .children()
            .into_iter()
            .filter(|s| !s.declaration())
            .collect();
        let mut ty = Undef;
        for (i, stmt) in stmts.iter().enumerate() {
            let last = tail && i + 1 == stmts.len();
            if stmt.kind() == "conditional_statement" {
                ty = self.branch(*stmt, last)
            } else {
                let expr = if stmt.kind() == "expression_statement" {
                    stmt.first().unwrap_or(*stmt)
                } else {
                    *stmt
                };
                ty = self.expr(expr);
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
    pub(super) fn refine(&mut self, cond: Expr<'_>, truth: bool) {
        let (var, present) = match cond.kind() {
            "func1op_call_expression" if cond.get("function") == "defined" => (cond.first(), truth),
            "scalar" if truth => (Some(cond), true),
            "logical_not_expression" | "unary_expression"
                if matches!(cond.get("operator"), "!" | "not") =>
            {
                if let Some(arg) = cond.first() {
                    self.refine(arg, !truth)
                }
                return;
            }
            _ => return,
        };
        if let Some(slot) = var.and_then(|x| self.env.get_mut(x.text())) {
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
            } else {
                a.join(b)
            };
        }
    }
    pub(super) fn branch(&mut self, n: Expr<'_>, tail: bool) -> Ty {
        let Some(cond) = n.field("condition") else {
            return Unknown;
        };
        self.expr(cond);
        let base = self.env.clone();
        let post = n.kind() == "postfix_conditional_expression";
        let unless = if post {
            n.first().is_some_and(|x| {
                n.text()[x.span().end - n.span().start..]
                    .trim_start()
                    .starts_with("unless")
            })
        } else {
            n.text().starts_with("unless")
        };
        self.refine(cond, !unless);
        let a = if let Some(block) = n.field("block") {
            self.block(block, tail)
        } else if let Some(e) = n.field("consequent").or_else(|| n.first()) {
            self.expr(e)
        } else {
            Unknown
        };
        let left = std::mem::replace(&mut self.env, base.clone());
        self.refine(cond, unless);
        let b = if let Some(alt) = n.field("alternative") {
            self.expr(alt)
        } else if let Some(other) = n.child("elsif") {
            self.branch(other, tail)
        } else if let Some(block) = n.child("else").and_then(|e| e.field("block")) {
            self.block(block, tail)
        } else {
            if tail {
                self.check_result(None, n, &Undef, false)
            }
            Undef
        };
        self.merge(base, left, self.env.clone(), &a, &b);
        a.join(b)
    }
}

mod alias;
mod backedge;
mod callback;
mod caught;
mod guards;
mod instances;
mod iteration;
mod length;
mod mutation;
pub(super) mod nested;
pub(super) mod order;
mod path;
pub(super) mod records;
mod reference;
pub(super) mod relations;
mod store;
mod topic;

use super::*;
pub(super) use mutation::Mutation;
pub(super) use store::Store;

// A true conjunction or false disjunction selects the evaluated right
// operand. Keep only its differences from the joined continuation.
#[derive(Clone)]
pub(super) struct RightEdge {
    changed: Env,
    removed: Vec<Binding>,
    facts: Option<order::Facts>,
}
impl Check<'_> {
    pub(super) fn remember_right(&mut self, id: usize, mut evaluated: Env, facts: order::Facts) {
        let removed = self
            .env
            .keys()
            .filter(|k| !evaluated.contains_key(*k))
            .cloned()
            .collect();
        evaluated.retain(|key, value| self.env.get(key) != Some(value));
        let facts = (facts != self.body.flow.facts).then_some(facts);
        self.body.tests.evaluated_right.insert(
            id,
            RightEdge {
                changed: evaluated,
                removed,
                facts,
            },
        );
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Arm {
    Expression,
    Tail,
    List,
}

// A conditional write updates the elements of a container. Keep the
// container outside the union so iteration still projects element types.
// A callback may be skipped even if its potential return is unknown.
fn merge_values(a: Ty, b: Ty, keep_alternative: bool) -> Ty {
    match (a, b) {
        (Hash(x), Hash(y)) => Hash(Box::new(x.join(*y))),
        (Array(x), Array(y)) => x.join(*y).array(),
        (Array(x), Tuple(ys)) | (Tuple(ys), Array(x)) if keep_alternative => {
            ys.into_iter().fold(*x, Ty::join).array()
        }
        (Unknown, known) | (known, Unknown)
            if keep_alternative && !matches!(known, Unknown | Any | Never) =>
        {
            Union(vec![Unknown]).join(known)
        }
        (x, y) => x.join(y),
    }
}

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
        let bare = n.kind() == "block_statement";
        if bare {
            self.body.flow.loop_exits.push((n.id(), vec![]));
        }
        let block = self.program.instruction(n);
        let stmts = &block.inputs;
        let mut entries = None;
        let mut ty = Undef;
        for (i, stmt) in stmts.iter().enumerate() {
            let last = tail && i + 1 == stmts.len();
            if stmt.kind() == "subroutine_declaration_statement" {
                let map = entries.get_or_insert_with(|| self.sibling_entries(&stmts[i..]));
                let old = self.env.clone();
                if let Some(input) = map.get(stmt.get("name")) {
                    nested::enter(&mut self.env, input);
                }
                ty = self.expr(*stmt);
                self.env = old;
                continue;
            }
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
        if bare {
            for exit in self.body.flow.loop_exits.pop().unwrap().1 {
                self.merge(saved.clone(), self.env.clone(), exit, &ty, &Void);
                ty = ty.join(Undef);
            }
        }
        self.restore_locals(saved);
        ty
    }
    pub(super) fn restore_locals(&mut self, saved: Env) {
        // Discard inner declarations while keeping writes to visible outer slots.
        self.env = saved
            .into_iter()
            .map(|(k, old)| {
                if captures::binding(&k) {
                    return (k, old);
                }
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
        let reachable = expr.filter(|_| *ty != Never);
        let numeric = match ty {
            Int | Num => NumericUse::Always,
            Undef => NumericUse::IfNonempty,
            _ => reachable.map_or(NumericUse::Unknown, |v| self.return_numeric(v)),
        };
        let path = reachable.and_then(|v| self.projection(v));
        let class = reachable.and_then(|v| self.instance(v));
        if self.body.late_result
            && let Some(expr) = reachable
            && (ty.class_name().is_some() || matches!(class, Some(index::Instance::Fixed(_))))
            && !self.dynamic_receiver(expr)
            && class != Some(index::Instance::Invocant)
        {
            self.out.emit(
                expr.span(),
                "TypeMismatch",
                "__CLASS__ return must preserve the receiver class",
            );
        }
        let list = reachable.and_then(|v| self.list_result(v, ty));
        if explicit {
            self.capture_exit();
        }
        self.body.result.record(ty, path, list, class, numeric);
        let Some(expected) = self.body.result.expected.clone() else {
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
    pub(super) fn merge(&mut self, base: Env, a: Env, b: Env, ta: &Ty, tb: &Ty) {
        self.env = base;
        // A guard such as "next unless /.../" introduces captures only on
        // the continuing edge. They may have no previous slot in the base.
        if (*ta == Never) != (*tb == Never) {
            let live = if *ta == Never { &b } else { &a };
            self.invalidate_captures();
            self.env.extend(
                live.iter()
                    .filter(|(key, _)| captures::binding(key))
                    .map(|(key, s)| (key.clone(), s.clone())),
            );
        }
        // When a branch initializes several pads, a defined value from that
        // arm proves the same arm initialized its companions. Share the
        // witnesses per direction, with no quadratic scan of large environments.
        let witnesses = if *ta != Never && *tb != Never {
            [
                relations::witnesses(&self.env, &a, &b),
                relations::witnesses(&self.env, &b, &a),
            ]
        } else {
            [None, None]
        };
        for (k, slot) in &mut self.env {
            // A returning arm contributes no facts to the continuation.
            let mut first = true;
            for (env, ret) in [(&a, ta), (&b, tb)] {
                if *ret != Never
                    && let Some(other) = env.get(k)
                {
                    if first && slot.def == other.def {
                        slot.origins.clone_from(&other.origins);
                        slot.identity = other.identity;
                        slot.referent = other.referent.clone();
                        slot.witnesses = other.witnesses.clone();
                        slot.shape = other.shape.clone();
                        slot.relation = other.relation;
                        // Start with the first *live* edge, not the fact
                        // before the conditional. Both arms may establish it.
                        slot.numeric = other.numeric || matches!(other.current, Int | Num);
                    }
                    first = false;
                    if slot.identity != other.identity {
                        slot.identity = None;
                    }
                    if slot.referent != other.referent {
                        slot.referent = None;
                    }
                    if slot.witnesses != other.witnesses {
                        slot.witnesses = None;
                    }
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
            let get = |env: &Env| {
                env.get(k)
                    .filter(|s| s.def == slot.def)
                    .unwrap_or(slot)
                    .current
                    .clone()
            };
            let (a, b) = (get(&a), get(&b));
            if slot.current == Undef {
                for (value, ids) in [(&a, &witnesses[0]), (&b, &witnesses[1])] {
                    if ids.as_ref().is_some_and(|v| v.contains(&slot.def.start))
                        && !value.uncertain()
                        && value.defined() == *value
                    {
                        slot.witnesses = ids.clone();
                    }
                }
            }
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
                merge_values(
                    a,
                    b,
                    matches!(&slot.current,Union(xs) if xs.contains(&Unknown)),
                )
            };
            // Numeric storage alone is not a textual validation fact.
            if matches!(slot.current, Int | Num) {
                slot.numeric = false;
            }
        }
    }
    pub(super) fn branch(&mut self, n: Expr<'_>, tail: bool) -> Ty {
        self.evaluate_branch(n, if tail { Arm::Tail } else { Arm::Expression })
    }

    pub(super) fn list_branch(&mut self, n: Expr<'_>) -> Ty {
        self.typed_expr(n, |c| c.evaluate_branch(n, Arm::List))
    }

    fn evaluate_branch(&mut self, n: Expr<'_>, context: Arm) -> Ty {
        let tail = context == Arm::Tail;
        self.body.params.past_decision = true;
        let branch = self.program.instruction(n);
        let &[cond, yes, ref rest @ ..] = branch.inputs.as_slice() else {
            return Unknown;
        };
        // Context selects the evaluation of both arms before either runs.
        let context_test =
            crate::stdlib::candidate(cond.text().strip_suffix("()").unwrap_or(cond.text()))
                .is_some_and(|b| {
                    b.plan.test_context
                        && (cond.text().starts_with("CORE::")
                            || (!self.imports.contains_key(b.name)
                                && self.lookup(b.name).is_none()))
                });
        if branch.op == Op::Select && context_test && rest.len() == 1 {
            let prior = self.env.clone();
            // Early returns inside either arm are also context-specific.
            let start = self.body.result.count();
            let list = self.list_arm(yes);
            let list = self.body.result.finish_arm(start, list, lists::return_list);
            let left = std::mem::replace(&mut self.env, prior.clone());
            let scalar = self.scalar(rest[0]);
            let scalar = self
                .body
                .result
                .finish_arm(start, scalar, lists::scalar_projection);
            self.merge(prior, left, self.env.clone(), &list, &scalar);
            return Context(Box::new(scalar), Box::new(list));
        }
        let inverted = matches!(branch.op, Op::Branch { inverted: true, .. });
        self.expr(cond);
        if self.body.params.entry_branch == Some(n.id())
            && let Some(truth) = self.argument_test(cond)
        {
            self.body.flow.facts.add(cond.text(), truth);
            self.refine(cond, truth);
            if truth != inverted {
                return self.arm(yes, context);
            }
            if let Some(no) = rest.first() {
                return self.arm(*no, context);
            }
            if tail {
                self.check_result(None, n, &Undef, false);
            }
            return Undef;
        }
        let base = self.env.clone();
        let initial = self.body.flow.facts.clone();
        self.body.flow.facts.add(cond.text(), !inverted);
        self.refine(cond, !inverted);
        self.ambient_guard(cond, !inverted);
        let normalized = if !inverted
            && rest.is_empty()
            && yes.get("operator") == "="
            && yes.get("right") == cond.text()
            && let Some(var) = Self::referent(cond)
            && var.text() == yes.get("left")
        {
            self.instance(var)
                .map(|class| (self.program.binding(var), class))
        } else {
            None
        };
        let prior_returns = self.body.result.count();
        let present = if !inverted
            && matches!(
                self.standard_input(cond),
                Some(crate::stdlib::Evaluation::Probe { defined: true })
            ) {
            self.program
                .instruction(cond)
                .inputs
                .first()
                .and_then(|v| self.id_of(*v))
                .filter(|id| self.body.params.optional.insert(*id))
        } else {
            None
        };
        let input = self.body.params.arguments;
        // A reference accepted on one path may have been converted
        // to a scalar by the time the paths rejoin.
        let tested = self
            .ref_binding(cond)
            .and_then(|key| self.env.get(&key).map(|slot| slot.def.start))
            .filter(|id| {
                self.body.params.positions.contains_key(id) && !self.body.flow.stores.contains(id)
            });
        let a = self.arm(yes, context);
        let left_class = (branch.op == Op::Select)
            .then(|| self.selected_class(cond, yes))
            .flatten();
        let left_args = std::mem::replace(&mut self.body.params.arguments, input);
        let list_end = self.body.result.count();
        if let Some(id) = present {
            self.body.params.optional.remove(&id);
        }
        if inverted
            && context_test
            && yes.kind() == "return_expression"
            && self.body.result.expected.is_none()
        {
            self.body.result.separate_scalar_exit(prior_returns);
        }
        let left = std::mem::replace(&mut self.env, base.clone());
        let left_facts = std::mem::replace(&mut self.body.flow.facts, initial);
        self.body.flow.facts.add(cond.text(), inverted);
        self.refine(cond, inverted);
        self.ambient_guard(cond, inverted);
        let residual = (cond.get("operator") == "isa")
            .then(|| {
                let var = cond.field("left")?;
                self.env
                    .get(&self.program.binding(var))
                    .map(|s| s.current.clone())
            })
            .flatten();
        let b = if let Some(no) = rest.first() {
            self.arm(*no, context)
        } else if residual == Some(Never) {
            Never
        } else {
            if tail {
                if let Some(t) =
                    residual.filter(|t| t.class_name().is_some() || matches!(t, Union(_)))
                    && self.body.result.expected.as_ref().is_some_and(|ret| {
                        !matches!(ret, Void) && ret.accepts(&Undef) == Verdict::Error
                    })
                {
                    self.out
                        .emit(n.span(), "NonExhaustive", format!("missing return for {t}"))
                } else {
                    self.check_result(None, n, &Undef, false)
                }
            }
            Undef
        };
        if let Some(id) = tested
            && self.body.flow.stores.contains(&id)
        {
            self.body.params.converted_references.insert(id);
        }
        // Both arms start with the same @_. After the join a consumed
        // argument can only be identified on a sole surviving path.
        if branch.op == Op::Select
            && let Some(&no) = rest.first()
        {
            let right_class = self.instance(no);
            let selected = if a == Never {
                right_class
            } else if b == Never || left_class == right_class {
                left_class
            } else {
                None
            };
            if let Some(class) = selected {
                self.remember_instance(n, class);
            }
        }
        self.body.params.join_arguments(left_args, &a, &b);
        if tail
            && !inverted
            && !rest.is_empty()
            && context_test
            && self.body.result.expected.is_none()
            && !self.body.result.has_scalar_exit()
        {
            let scalar = self.body.result.finish_arm(
                list_end,
                lists::scalar_projection(b.clone()),
                lists::scalar_projection,
            );
            let list = self.body.result.finish_arm(
                prior_returns,
                lists::return_list(a.clone()),
                lists::return_list,
            );
            self.merge(base, left, self.env.clone(), &a, &b);
            let result = builtins::contexts(scalar, list);
            self.body.result.push_contextual(result.clone());
            return result;
        }
        self.body.flow.facts.join_arm(left_facts, &b, &a);
        self.merge(base, left, self.env.clone(), &a, &b);
        if rest.is_empty() && !inverted {
            self.guarded_write(cond, yes, &a);
            if let Some((key, class)) = normalized
                && let Some(slot) = self.env.get_mut(&key)
            {
                slot.shape = Some(std::sync::Arc::new(relations::Shape::Instance(class)));
            }
        }
        if context == Arm::List {
            lists::join_rows(a, b)
        } else {
            a.join(b)
        }
    }

    fn arm(&mut self, n: Expr<'_>, context: Arm) -> Ty {
        if context == Arm::List {
            return self.sequence(n.list());
        }
        let tail = context == Arm::Tail;
        match self.program.instruction(n).op {
            Op::Block => self.block(n, tail),
            Op::Branch {
                statement: true, ..
            } => self.branch(n, tail),
            _ => self.expr(n),
        }
    }
}

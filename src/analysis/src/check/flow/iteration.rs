//! Loop inputs are evaluated before the body, including statement modifiers.
//! Merge outer writes with the zero-iteration path. Iterators are localized.
use super::*;

impl Check<'_> {
    // A captured, nonempty literal delimiter is itself in the split result.
    fn captured_separator(&self, list: Expr<'_>) -> bool {
        let Some((_, pattern, input)) = self.partition(list).filter(|(parts, _, _)| {
            parts.captured_literal && list.field("arguments").is_some_and(|a| a.list().len() == 2)
        }) else {
            return false;
        };
        matches!(self.env.get(&self.program.binding(input)).and_then(|s|s.shape.as_deref()),Some(relations::Shape::Contains(lit)) if pattern.text()==format!("/({lit})/"))
    }

    // One unconditional append into an initially empty list per input.
    // Keep the element type even on the empty path. Only a corresponding
    // index range proves that a read is in bounds.
    fn parallel_array(&self, n: Expr<'_>, before: &Env) -> Option<(Binding, usize, Ty)> {
        let input = n.field("list").filter(|v| v.kind() == "array")?;
        let block = n.field("block")?;
        let source = before.get(&self.program.binding(input))?;
        let frame = self.body.flow.loop_exits.last()?;
        if !frame.last.is_empty() || !frame.next.is_empty() || !frame.redo.is_empty() {
            return None;
        }
        let append = block
            .children()
            .into_iter()
            .filter(|s| s.kind() == "expression_statement")
            .filter_map(Expr::first)
            .find(|x| self.standard_input(*x).is_some_and(|eval| eval.appends()))?;
        let args = append.field("arguments")?.list();
        let [dest, item] = args.as_slice() else {
            return None;
        };
        if dest.kind() != "array" || lists::spread_node(*item) || self.bound(*dest).is_some() {
            return None;
        }
        let key = self.program.binding(*dest);
        let ty = match (&before.get(&key)?.current, &self.env.get(&key)?.current) {
            (Tuple(old), Tuple(new)) if old.is_empty() && new.len() == 1 => new[0].clone(),
            (Array(old), Array(new)) if **old == Never && **new != Never => *new.clone(),
            _ => return None,
        };
        let mut pending = vec![block];
        while let Some(x) = pending.pop() {
            if x.kind() == "array"
                && (x.text() == input.text() || x.text() == dest.text() && x.span() != dest.span())
            {
                return None;
            }
            if matches!(x.kind(), "loopex_expression" | "goto_expression") {
                return None;
            }
            pending.extend(x.children());
        }
        Some((key, source.def.start, ty.array()))
    }

    pub(in crate::check) fn iteration(&mut self, n: Expr<'_>) -> Ty {
        let Some(plan) = crate::ir::Iteration::read(n) else {
            return Unknown;
        };
        // A guard outside the loop does not dominate the next iteration
        // after a possible write on the back edge.
        self.body.flow.facts.ambient.clear();
        self.widen_loop_arrays(n);
        let mut before = self.env.clone();
        let facts = self.body.flow.facts.clone();
        if let Some(init) = plan.init {
            self.expr(init);
            // The initializer runs even if the first test fails. Retain writes
            // to outer lexicals and exclude loop-local declarations at exit.
            for (key, slot) in &mut before {
                if let Some(current) = self.env.get(key).filter(|s| s.def == slot.def) {
                    slot.clone_from(current);
                }
            }
        }
        let list = plan.list;
        let mut localized = None;
        let mut known_nonempty = false;
        if let Some(list) = list {
            let element = self.elements(Some(list));
            let var = plan.variable;
            let key = var.map_or_else(|| Binding::Named("$_".into()), |v| self.program.binding(v));
            let shape = self
                .env
                .get(&self.program.binding(list))
                .and_then(|s| s.shape.clone());
            known_nonempty = (list.kind() == "array"
                && self.env.get(&self.program.binding(list)).is_some_and(|s| {
                    matches!(&s.current, Tuple(items) if !items.is_empty())
                        || s.minimum_length() > 0
                }))
                || plan.nonempty()
                || self.captured_separator(list)
                || matches!(shape.as_deref(),Some(relations::Shape::Words(keys)) if !keys.is_empty());

            if let Some(v) = var {
                self.define(v, None, element);
            } else {
                self.env.insert(
                    key.clone(),
                    Slot {
                        referent: None,
                        witnesses: None,
                        shape: None,
                        relation: Relation::None,
                        numeric: false,
                        identity: Some(n.span().start),
                        origins: BTreeSet::from([n.span().start]),
                        def: n.span(),
                        current: element,
                    },
                );
            }
            let relation = self.iterator_relation(list);
            let slot = self.env.get_mut(&key).unwrap();
            if matches!(slot.current, Record(_))
                && self.body.values.record_results.contains(&list.id())
            {
                slot.referent = Some(std::sync::Arc::new(slot.current.clone()));
            }
            slot.relation = relation;
            slot.shape = shape;
            // The iterator has its own binding but aliases input storage.
            // Keep branch writes until every exit has been merged.
            let id = slot.def.start;
            self.body.flow.callback_stores.insert(id, Never);
            localized = Some((key, id, list, slot.current.clone()));
        }
        self.body.params.past_decision = true;
        self.widen_loop_records(n, plan);
        let (range, _) = self.loop_pass(n, plan, &mut before);
        if let Some((key, ..)) = &localized {
            self.env.remove(key);
        }
        let parallel = self.parallel_array(n, &before);
        self.body.flow.facts.common(&facts);
        self.merge(
            before.clone(),
            before.clone(),
            self.env.clone(),
            if known_nonempty || plan.post_test {
                &Never
            } else {
                &Void
            },
            &Void,
        );
        if let Some((counter, limit)) = range {
            self.initialized_prefix(n, &counter, limit);
        }
        if let Some((key, id, ty)) = parallel
            && let Some(slot) = self.env.get_mut(&key)
        {
            slot.current = ty;
            slot.relation = Relation::Repeated(id);
        }
        for mut exit in self.body.flow.loop_exits.pop().unwrap().exits() {
            if let Some(var) = n.field("variable") {
                exit.remove(&self.program.binding(var));
            }
            self.merge(before.clone(), self.env.clone(), exit, &Void, &Void);
        }
        if let Some((_, id, list, element)) = localized {
            let writes = self.body.flow.callback_stores.remove(&id).unwrap_or(Never);
            self.list_writes(n, &list.list(), &writes, &element);
        }
        Unknown
    }

    // The initializer and list are outside the repeating part of a loop.
    pub(super) fn loop_pass(
        &mut self,
        n: Expr<'_>,
        plan: crate::ir::Iteration<'_>,
        before: &mut Env,
    ) -> (Option<(Binding, usize)>, bool) {
        self.body
            .flow
            .loop_exits
            .push(body::LoopFrame::new(plan.site));
        let post_test = plan.post_test;
        if post_test {
            self.expr(plan.body);
        }
        if let Some(cond) = plan.test {
            self.expr(cond);
            // A pre-test condition executes even for a zero-trip loop.
            // Its assignments belong to both the entry and the exit.
            if !post_test {
                for (key, slot) in before.iter_mut() {
                    if let Some(after) = self.env.get(key).filter(|s| s.def == slot.def) {
                        slot.clone_from(after);
                    }
                }
            }
            // A do block runs before its test. The normal continuation
            // therefore sees the exit condition, not the loop body guard.
            let until = plan.until;
            self.refine(cond, until == post_test);
            if let Some(form) = crate::stdlib::environment::form(cond.kind())
                && let Some(name) = form.binding
            {
                let value = lists::scalar_projection(form.result.clone());
                let topic = self
                    .env
                    .entry(Binding::Named(name.into()))
                    .or_insert_with(|| Slot::implicit(Unknown));
                topic.current = if until == post_test {
                    value.defined()
                } else {
                    Undef
                };
                topic.numeric = false;
            }
        }
        let range = self.counted_range(n);
        if let Some((ref counter, limit)) = range
            && let Some(slot) = self.env.get_mut(counter)
        {
            slot.relation = Relation::Below(limit);
        }
        let mut continues = if let Some(block) = n.field("block") {
            self.block(block, false) != Never
        } else if let Some(expr) = n.first().filter(|_| !post_test) {
            self.expr(expr) != Never
        } else {
            true
        };
        // next reaches the step. last leaves the loop, and redo bypasses
        // the step. Neither may seed the ordinary next-iteration state.
        for edge in std::mem::take(&mut self.body.flow.loop_exits.last_mut().unwrap().next) {
            self.merge(
                before.clone(),
                self.env.clone(),
                edge,
                if continues { &Void } else { &Never },
                &Void,
            );
            continues = true;
        }
        if continues && let Some(step) = plan.step {
            continues = self.expr(step) != Never;
        }
        (range, continues)
    }

    pub(in crate::check) fn increment(&mut self, n: Expr<'_>) -> Ty {
        let Some(arg) = n.field("operand") else {
            return Unknown;
        };
        // Increment autovivifies a missing key on an extensible record.
        // A declared storage contract still checks missing fields.
        let old = if arg.kind() == "hash_element_expression"
            && arg.first().is_some_and(|base| {
                let binding = self.element_binding(arg, base);
                self.binding_bound(&binding).is_none() && self.env.contains_key(&binding)
            }) {
            self.probe_element(arg)
        } else {
            self.expr(arg)
        };
        if matches!(arg.kind(), "arraylen" | "arraylen_deref_expression") {
            if old != Never {
                self.write_last_index(arg);
            }
            return old;
        }
        if arg.kind() == "hash_element_expression" {
            self.check_slot_write(arg);
            self.body.tests.counters.insert(arg.text().into());
        }
        let new = match old {
            Int | Undef | Bool => Int,
            Union(ref items) if items.iter().all(|x| matches!(x, Int | Undef | Bool)) => Int,
            Num => Num,
            Str if n.text().contains("++") => Str,
            _ => Unknown,
        };
        if arg.kind() == "hash_element_expression"
            && new != Unknown
            && let Some(base) = arg.first()
        {
            let key = self.element_binding(arg, base);
            if let Some(Hash(t)) = self.binding_bound(&key).cloned() {
                self.check_arg(arg, &t, &new, "increment");
            }
            self.store_element(arg, &new);
        }
        if arg.kind() == "scalar" {
            self.mutate_slot(
                arg,
                self.program.binding(arg),
                Mutation::Replace(new.clone()),
                "increment",
            );
        }
        // Perl exposes zero for an uninitialized postfix increment.
        // Decrement returns the old undef even though it also writes an Int.
        if n.kind() != "postinc_expression" {
            new
        } else if n.get("operator") == "++" {
            match old {
                Undef => Int,
                Union(ref arms) if arms.contains(&Undef) => old.defined().join(Int),
                _ => old,
            }
        } else {
            old
        }
    }
}

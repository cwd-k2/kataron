//! A Perl list callback localizes $_ but aliases its storage to one input.
//! A write on any path (even just before return) can affect the next read.
//! Evaluate the list once, before binding the topic. Join with the path
//! where no callback ran, without losing the identity of an outer topic.
use super::*;
use kataron_models::catalog::TopicBlock;

impl Check<'_> {
    pub(in crate::check) fn topic_callback(
        &mut self,
        site: Expr<'_>,
        block: Expr<'_>,
        inputs: &[Expr<'_>],
        op: TopicBlock,
    ) -> Ty {
        let (element, _) = self.with_topic(block, inputs, |checker| {
            // A prototype block has its own arguments and return target.
            let args = Binding::Named("@_".into());
            let old = checker
                .env
                .insert(args.clone(), Slot::implicit(Tuple(vec![])));
            let mut frame = checker.body.closure(false);
            frame.flow.facts = checker.body.flow.facts.clone();
            frame.flow.callback_stores = std::mem::take(&mut checker.body.flow.callback_stores);
            let outer = std::mem::replace(&mut checker.body, frame);
            let tail = checker.block(block, true);
            let inner = std::mem::replace(&mut checker.body, outer);
            checker.env.remove(&args);
            if let Some(old) = old {
                checker.env.insert(args, old);
            }
            let (effects, _) = checker
                .body
                .effects
                .absorb(inner.effects, false, inner.flow.exits);
            checker.observe(site, "list predicate", &effects);
            checker.body.flow.callback_stores = inner.flow.callback_stores;
            checker.body.flow.writes.extend(inner.flow.writes);
            checker.body.flow.stores.extend(inner.flow.stores);
            checker.body.flow.facts.common(&inner.flow.facts);
            tail
        });
        match op {
            TopicBlock::Selected => element.nullable(),
            TopicBlock::Predicate => Bool,
        }
    }

    pub(in crate::check) fn with_topic(
        &mut self,
        block: Expr<'_>,
        inputs: &[Expr<'_>],
        evaluate: impl FnOnce(&mut Self) -> Ty,
    ) -> (Ty, Ty) {
        let elem = self.sequence_element(
            inputs
                .iter()
                .copied()
                .filter(|x| x.kind() != "stub_expression" || x.text() != "()")
                .collect(),
        );
        let key = Binding::Named("$_".into());
        let before = self.env.clone();
        let unreachable = (elem == Never).then(|| self.body.clone());
        let outer_stores = std::mem::take(&mut self.body.flow.callback_stores);
        self.body.flow.track_captures(&before);
        let facts = self.body.flow.facts.clone();
        let id = block.span().start;
        let relation = match inputs {
            [one] => self.iterator_relation(*one),
            _ => Relation::None,
        };
        let slot = Slot {
            def: block.span(),
            identity: Some(id),
            origins: BTreeSet::from([id]),
            relation,
            ..Slot::implicit(elem.clone())
        };
        self.env.insert(key.clone(), slot);
        self.body.flow.callback_stores.insert(id, Never);
        self.body.params.past_decision = true;
        let result = evaluate(self);
        if let Some(body) = unreachable {
            self.env = before;
            self.body = body;
            return (Never, Never);
        }
        let writes = self.body.flow.callback_stores.remove(&id).unwrap_or(Never);
        self.env.remove(&key);
        if let Some(saved) = before.get(&key) {
            self.env.insert(key, saved.clone());
        }
        self.body.flow.facts.common(&facts);
        let after = std::mem::take(&mut self.env);
        self.merge(before.clone(), before, after, &Void, &Void);
        let captured = std::mem::replace(&mut self.body.flow.callback_stores, outer_stores);
        for slot in self.env.values_mut() {
            if let Some(value) = captured.get(&slot.def.start).filter(|t| **t != Never) {
                slot.current = slot.current.clone().join(value.clone());
                self.body.flow.record_store(slot.def.start, value);
            }
        }
        self.list_writes(block, inputs, &writes, &elem);
        (elem.join(writes), result)
    }

    pub(super) fn list_writes(
        &mut self,
        site: Expr<'_>,
        inputs: &[Expr<'_>],
        writes: &Ty,
        elem: &Ty,
    ) {
        if *writes == Never || *elem == Never {
            return;
        }
        self.observe(site, "aliased list write", &Effects::label("State"));
        for &input in inputs {
            self.apply_topic_write(input, writes, elem);
        }
    }

    fn apply_topic_write(&mut self, input: Expr<'_>, written: &Ty, prior: &Ty) {
        match input.kind() {
            "scalar" => self.mutate_slot(
                input,
                self.program.binding(input),
                Mutation::Possible(written.clone()),
                "aliased scalar",
            ),
            "array" | "array_deref_expression" => {
                let base = aggregate_base(input);
                let key = self.program.binding(base);
                let Some(source) = self.env.get(&key) else {
                    return;
                };
                let origins = source.origins.clone();
                match self.binding_bound(&key).cloned() {
                    Some(Array(t)) => self.check_arg(input, &t, written, "aliased element"),
                    Some(Tuple(items) | TupleRef(items)) => {
                        for t in items {
                            self.check_arg(input, &t, written, "aliased element");
                        }
                    }
                    _ => {}
                }
                let targets: Vec<_> = self
                    .env
                    .iter()
                    .filter(|(k, slot)| **k == key || !slot.origins.is_disjoint(&origins))
                    .map(|(k, _)| k.clone())
                    .collect();
                for target in targets {
                    self.forget(&target);
                    let slot = self.env.get_mut(&target).unwrap();
                    self.body.flow.writes.extend(&slot.origins);
                    self.body.flow.stores.insert(slot.def.start);
                    match &mut slot.current {
                        Array(t) => **t = t.as_ref().clone().join(written.clone()),
                        Tuple(items) | TupleRef(items) => {
                            for t in items {
                                *t = t.clone().join(written.clone())
                            }
                        }
                        _ => slot.current = Unknown,
                    }
                }
                self.body.flow.facts = Default::default();
            }
            "array_element_expression" | "hash_element_expression" => {
                // Reuse the normal storage path. Do not evaluate the index
                // or the receiver a second time to recover its input type.
                if let Some(base) = input.first() {
                    let key = self.element_binding(input, base);
                    let layout = self
                        .env
                        .get(&key)
                        .and_then(|slot| self.receiver_layout(&slot.current));
                    if let Some(bound) = layout.or_else(|| self.binding_bound(&key).cloned()) {
                        let index = input
                            .field("key")
                            .or_else(|| input.field("index"))
                            .map(|v| v.text())
                            .unwrap_or("");
                        let expected = match bound {
                            Array(t) | Hash(t) => Some(*t),
                            Record(fs) | Open(fs, _) => fs
                                .get(index.trim_matches(['\'', '"']))
                                .map(|(t, _)| t.clone()),
                            Tuple(_) | TupleRef(_) => {
                                Some(aggregate::array_slot(bound, index, true))
                            }
                            _ => None,
                        };
                        if let Some(t) = expected {
                            self.check_arg(input, &t, written, "aliased element");
                        }
                    }
                }
                self.store_element(input, &prior.clone().join(written.clone()));
            }
            "assignment_expression" => {
                if let Some(left) = input.field("left") {
                    self.apply_topic_write(left.field("variable").unwrap_or(left), written, prior);
                }
            }
            "parenthesized_expression" | "list_expression" => {
                for item in input.list() {
                    self.apply_topic_write(item, written, prior)
                }
            }
            _ => {}
        }
    }
}

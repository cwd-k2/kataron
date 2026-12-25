//! A block eval shares the lexical environment and @_ but catches its own
//! returns and exceptions. A string eval remains a dynamic code boundary.
use super::*;
impl Check<'_> {
    pub(in crate::check) fn scoped_block(
        &mut self,
        site: Expr<'_>,
        block: Expr<'_>,
        catch: bool,
    ) -> Ty {
        let before = self.env.clone();
        let mut outer = std::mem::take(&mut self.body);
        self.body.preview = outer.preview;
        self.body.inputs.clone_from(&outer.inputs);
        self.body.constraints = std::mem::take(&mut outer.constraints);
        self.body.text_cases = std::mem::take(&mut outer.text_cases);
        self.body.open_arguments = outer.open_arguments;
        self.body.invocant = outer.invocant;
        self.body.routine.clone_from(&outer.routine);
        self.body.classes = outer.classes;
        self.body.stores.clone_from(&outer.stores);
        self.body.arguments = outer.arguments;
        self.body.facts = outer.facts.clone();
        let tail = self.block(block, true);
        let inner = std::mem::replace(&mut self.body, outer);
        let value = inner.result_type(tail);
        let mut effects = inner.effects;
        let may_fail = catch
            && (effects.labels.remove("Exn")
                || inner.uncertain
                || !effects.vars.is_empty()
                || !effects.products.is_empty());
        if inner.exits {
            effects.labels.insert("Exn".into());
            self.body.exits = true;
        }
        // The catch handles Exn only. Keep every other effect and any
        // unresolved operations from inside the block in the enclosing body.
        self.observe(
            site,
            if catch {
                "eval block"
            } else {
                "sort comparator"
            },
            &effects,
        );
        self.body.uncertain |= inner.uncertain;
        self.body.demands.calls.extend(inner.demands.calls);
        self.body.demands.numeric.extend(inner.demands.numeric);
        self.body.writes.extend(inner.writes);
        self.body.constraints = inner.constraints;
        self.body.text_cases = inner.text_cases;
        self.body.stores.extend(inner.stores);
        self.body.arguments = inner.arguments;
        self.body.invocant = inner.invocant;
        if !catch || may_fail || inner.returns.len() > 1 {
            // On an exception, stores after the throwing operation may
            // have been skipped. Never export a success-only refinement.
            self.body.facts = Default::default();
            self.merge(before.clone(), before, self.env.clone(), &Void, &Void);
        } else {
            self.body.facts = inner.facts;
        }
        if may_fail {
            // A failed eval produces no values in list context.
            value.join(builtins::contexts(Undef, Tuple(vec![])))
        } else {
            value
        }
    }
}

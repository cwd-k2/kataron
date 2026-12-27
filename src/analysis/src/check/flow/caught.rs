//! A block eval shares the lexical environment and @_ but catches its own
//! returns and exceptions. A string eval remains a dynamic code boundary.
use super::*;
impl Check<'_> {
    // Accumulate the state at each possible escape. Merely joining entry
    // with fallthrough loses stores subsequently overwritten on success.
    pub(in crate::check) fn capture_exit(&mut self) {
        let Some(prior) = self.body.flow.caught.take() else {
            return;
        };
        let live = std::mem::take(&mut self.env);
        self.merge(prior.clone(), prior, live.clone(), &Void, &Void);
        self.body.flow.caught = Some(std::mem::replace(&mut self.env, live));
    }

    // Each imported callback owns its returns. A throw can occur before
    // a write and the handler can be skipped even when the body ran.
    pub(in crate::check) fn imported_callback(&mut self, block: Expr<'_>) -> Ty {
        let before = self.env.clone();
        let outer = std::mem::take(&mut self.body);
        let tail = self.block(block, true);
        let body = std::mem::replace(&mut self.body, outer);
        self.unknown_effect();
        self.body.flow.writes.extend(body.flow.writes);
        self.merge(before.clone(), before, self.env.clone(), &Void, &Void);
        body.result.join_tail(tail)
    }

    pub(in crate::check) fn scoped_block(
        &mut self,
        site: Expr<'_>,
        block: Expr<'_>,
        catch: bool,
    ) -> Ty {
        let before = self.env.clone();
        let mut scope = self.body.shared_block();
        if catch {
            scope.flow.caught = Some(before.clone());
        }
        let outer = std::mem::replace(&mut self.body, scope);
        let tail = self.block(block, true);
        let mut inner = std::mem::replace(&mut self.body, outer);
        let value = inner.result.join_tail(tail);
        let (effects, may_fail) = self
            .body
            .effects
            .absorb(inner.effects, catch, inner.flow.exits);
        self.observe(
            site,
            if catch {
                "eval block"
            } else {
                "sort comparator"
            },
            &effects,
        );
        let merge_paths = !catch || may_fail || inner.result.count() > 1;
        self.body.params.absorb(inner.params);
        if merge_paths {
            let exits = inner.flow.caught.take().unwrap_or_else(|| before.clone());
            let normal = std::mem::take(&mut self.env);
            self.merge(before, exits, normal, &Void, &Void);
        }
        self.body.flow.absorb(inner.flow, merge_paths);
        if may_fail {
            // A failed eval produces no values in list context.
            value.join(builtins::contexts(Undef, Tuple(vec![])))
        } else {
            value
        }
    }
}

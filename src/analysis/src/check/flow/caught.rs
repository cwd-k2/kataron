//! A block eval shares the lexical environment and @_ but catches its own
//! returns and exceptions. A string eval remains a dynamic code boundary.
use super::*;
impl Check<'_> {
    // Each imported callback owns its returns. A throw can occur before
    // a write and the handler can be skipped even when the body ran.
    pub(in crate::check) fn imported_callback(&mut self, block: Expr<'_>) -> Ty {
        let before = self.env.clone();
        let outer = std::mem::take(&mut self.body);
        let tail = self.block(block, true);
        let body = std::mem::replace(&mut self.body, outer);
        self.body.effects.mark_unknown();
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
        let scope = self.body.shared_block();
        let outer = std::mem::replace(&mut self.body, scope);
        let tail = self.block(block, true);
        let inner = std::mem::replace(&mut self.body, outer);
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
        self.body.flow.absorb(inner.flow, merge_paths);
        if merge_paths {
            self.merge(before.clone(), before, self.env.clone(), &Void, &Void);
        }
        if may_fail {
            // A failed eval produces no values in list context.
            value.join(builtins::contexts(Undef, Tuple(vec![])))
        } else {
            value
        }
    }
}

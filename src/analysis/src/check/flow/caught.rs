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

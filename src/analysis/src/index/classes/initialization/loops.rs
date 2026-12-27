//! Meet only paths to the same destination. Exiting a loop never feeds its
//! head. Redo bypasses both the continuation and the condition.
use super::*;
use crate::ir::Iteration;

#[derive(Default)]
pub(super) struct Transfers<'a> {
    site: usize,
    last: Option<State<'a>>,
    next: Option<State<'a>>,
    redo: Option<State<'a>>,
}

impl<'a> Flow<'a> {
    pub(super) fn jump(&mut self, n: Expr<'a>, s: State<'a>) {
        if let Some(site) = n.loop_target()
            && let Some(frame) = self.loops.iter_mut().rev().find(|frame| frame.site == site)
        {
            let dest = if n.text().starts_with("last") {
                &mut frame.last
            } else if n.text().starts_with("next") {
                &mut frame.next
            } else {
                &mut frame.redo
            };
            *dest = merge(dest.take(), Some(s));
        } else {
            // A computed or unknown label can bypass all later stores.
            self.returns = Some(State::default());
        }
    }

    pub(super) fn iterate(&mut self, plan: Iteration<'a>, outer: State<'a>) -> Option<State<'a>> {
        let mut s = outer.clone();
        if let Some(init) = plan.init {
            s = self.step(init, s)?;
        }
        if let Some(list) = plan.list {
            // Foreach aliases list elements and localizes the loop variable.
            let iterator = plan.variable.map_or("$_", Expr::text);
            let binding = if let Some(key) = s.slot(crate::ir::ungroup(list)) {
                Identity::Field(key)
            } else {
                s.invalidate(list);
                Identity::Other
            };
            s.bind(iterator, binding);
        }
        let before_test = s.clone();
        if !plan.post_test
            && let Some(test) = plan.test
        {
            s = self.step(test, s)?;
        }
        let repeats = plan.repeats();
        let may_skip = !plan.bare && !plan.post_test && !plan.nonempty() && repeats != Some(true);
        if may_skip && repeats == Some(false) {
            s.leave(&outer);
            return Some(s);
        }
        let mut exits = may_skip.then(|| s.clone());
        let mut head = s;
        loop {
            self.loops.push(Transfers {
                site: plan.site,
                ..Default::default()
            });
            let tail = if plan.bare {
                self.sequence(plan.body, head.clone())
            } else {
                self.step(plan.body, head.clone())
            };
            let mut frame = self.loops.pop().unwrap();
            let mut advance = merge(tail, frame.next.take());
            if let Some(state) = &mut advance {
                state.leave(&head);
            }
            if let Some(step) = plan.step {
                self.loops.push(frame);
                advance = advance.and_then(|state| self.step(step, state));
                frame = self.loops.pop().unwrap();
                advance = merge(advance, frame.next);
            }
            exits = merge(exits, frame.last);
            if let Some(test) = plan.test {
                advance = advance.and_then(|mut state| {
                    state.leave(&before_test);
                    self.step(test, state)
                });
            }
            if repeats != Some(true) {
                exits = merge(exits, advance.clone());
            }
            let back = if repeats == Some(false) {
                None
            } else {
                advance
            };
            let Some(mut back) = merge(back, frame.redo) else {
                break;
            };
            back.leave(&head);
            // Descend over a fixed set of input slots and present fields.
            let mut next = head.clone();
            next.meet(&back);
            if next == head {
                break;
            }
            head = next;
        }
        exits.map(|mut s| {
            s.leave(&outer);
            s
        })
    }
}

//! Separate reading, partitioning and publishing array storage. A change is
//! visible through aliases only when the plan explicitly commits the edit.
use super::*;

#[derive(Default)]
pub(super) struct Edit {
    pub current: Option<Ty>,
    pub replacement: Option<Ty>,
    gap: Option<usize>,
}

fn range(len: usize, start: Option<Expr<'_>>, count: Option<Expr<'_>>) -> Option<crate::Span> {
    let integer = |v: Expr<'_>| aggregate::decimal_offset(v.text());
    let start = match start.map(integer) {
        None => 0,
        Some(Some(i)) if i < 0 => len.checked_sub(i.unsigned_abs())?,
        Some(Some(i)) => len.min(i as usize),
        _ => return None,
    };
    let end = match count.map(integer) {
        None => len,
        Some(Some(n)) if n < 0 => len.saturating_sub(n.unsigned_abs()).max(start),
        Some(Some(n)) => start.saturating_add(n as usize).min(len),
        _ => return None,
    };
    Some(start..end)
}

pub(super) fn elements(list: Ty) -> Ty {
    match list {
        Tuple(xs) => xs.into_iter().fold(Never, Ty::join),
        Array(t) => *t,
        other => other,
    }
}

impl Edit {
    pub fn cut(&mut self, start: Option<Expr<'_>>, count: Option<Expr<'_>>) -> Option<Ty> {
        let (retained, removed) = match self.current.take()? {
            Tuple(mut items) => {
                if let Some(span) = range(items.len(), start, count) {
                    self.gap = Some(span.start);
                    let old = items.drain(span).collect();
                    (Tuple(items), Tuple(old))
                } else {
                    let array = elements(Tuple(items)).array();
                    (array.clone(), array)
                }
            }
            array @ Array(_) => (array.clone(), array),
            _ => return None,
        };
        self.current = Some(retained);
        Some(removed)
    }

    pub fn fill(&mut self) {
        let current = self.current.take().expect("validated cut");
        let added = self.replacement.take().expect("validated list input");
        self.current = Some(match (current, added, self.gap) {
            (Tuple(mut items), Tuple(insert), Some(i)) => {
                items.splice(i..i, insert);
                Tuple(items)
            }
            (old, new, _) => elements(old).join(elements(new)).array(),
        });
    }
}

impl Check<'_> {
    pub(super) fn publish_array(&mut self, source: Expr<'_>, retained: Ty) {
        let key = self.program.binding(aggregate_base(source));
        self.forget(&key);
        if let Some(slot) = self.env.get(&key) {
            let origins = slot.origins.clone();
            self.body.flow.writes.extend(&origins);
            for (binding, slot) in &mut self.env {
                if !slot.origins.is_disjoint(&origins) {
                    slot.relation = Relation::None;
                    slot.shape = None;
                    slot.numeric = false;
                    slot.current = if binding == &key {
                        retained.clone()
                    } else {
                        match &retained {
                            Tuple(ts) => ts.iter().cloned().fold(Never, Ty::join).array(),
                            other => other.clone(),
                        }
                    }
                }
            }
        }
    }
}

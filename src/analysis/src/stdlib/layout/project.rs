//! Bounded field projection from a literal format and byte evidence.
use super::{Alphabet, Count, Field, Layout, next, parse};
use crate::types::{Ty, Ty::*, reduction::Value};

impl Field<'_> {
    fn outputs(&self, count: Option<isize>) -> Option<Option<isize>> {
        let Value::Int(n) = self.format.count.run(vec![Value::Int(count)]).ok()? else {
            return None;
        };
        Some(n)
    }

    pub(crate) fn advance(
        &self,
        position: usize,
        count: Option<isize>,
    ) -> Option<(Option<usize>, usize)> {
        use Value::Int;
        let inputs = vec![
            Int(Some(position.try_into().ok()?)),
            Int(Some(self.width.try_into().ok()?)),
            Int(count),
        ];
        let [Int(end), Int(Some(needed))] = self.format.advance.run(inputs).ok()?.product().ok()?
        else {
            return None;
        };
        let end = end.map(usize::try_from).transpose().ok()?;
        if end.is_some_and(|next| next < position) || (count.is_some() && end.is_none()) {
            return None;
        }
        Some((end, usize::try_from(needed).ok()?))
    }
}

// Optional fields may shift later outputs into earlier slots.
#[derive(Default)]
struct Projection {
    slots: Vec<Ty>,
    required: usize,
}

impl Projection {
    fn push(&mut self, ty: Ty, guaranteed: bool) {
        // A previous field of this type covered every reachable earlier
        // slot. The lower bound only increases, so each slot widens once.
        for prior in self.slots[self.required..].iter_mut().rev() {
            if *prior == ty {
                break;
            }
            *prior = prior.clone().join(ty.clone());
        }
        self.slots.push(ty);
        self.required += usize::from(guaranteed);
    }

    fn finish(mut self) -> (Ty, Ty) {
        for value in &mut self.slots[self.required..] {
            *value = value.clone().nullable();
        }
        (
            self.slots.first().cloned().unwrap_or(Undef),
            Tuple(self.slots),
        )
    }
}

// The alphabet supplies the output type, counting convention and unit size.
// No directive or function names are built into the scanner.
pub(crate) fn fields(
    alphabet: &Alphabet,
    template: &str,
    bytes: Option<usize>,
    minimum: usize,
) -> Option<(Ty, Ty)> {
    let mut fmt = match parse(alphabet, template)? {
        Layout::Fields(fmt) => fmt,
        Layout::RepeatGroup(group) => {
            let (_, Tuple(items)) = fields(alphabet, group, None, 0)? else {
                return None;
            };
            let [item] = items.as_slice() else {
                return None;
            };
            let item = item.defined();
            return Some((item.clone().nullable(), item.array()));
        }
    };
    let mut pos = Some(0);
    let mut result = Projection::default();
    while !fmt.is_empty() {
        let (field, count) = next(alphabet, &mut fmt)?;
        let units = match count {
            Count::Fixed(n) => Some(isize::try_from(i32::try_from(n).ok()?).ok()?),
            Count::Remaining => None,
        };
        let Some(outputs) = field.outputs(units)? else {
            if units.is_some() || !result.slots.is_empty() {
                return None;
            }
            let (_, needed) = field.advance(0, Some(1))?;
            let first = if minimum >= needed {
                field.ty.clone()
            } else {
                field.ty.clone().nullable()
            };
            return Some((first, field.ty.clone().array()));
        };
        let outputs = usize::try_from(outputs).ok()?;
        if outputs > 256 - result.slots.len() {
            return None;
        }
        for _ in 0..outputs {
            // The rest marker is terminal. Its unknown consumed length
            // cannot affect a later field, but the threshold still applies.
            let (end, needed) = field.advance(pos?, units)?;
            if bytes.is_some_and(|n| n < needed) {
                break;
            }
            pos = end;
            result.push(field.ty.clone(), minimum >= needed);
        }
    }
    Some(result.finish())
}

//! Bounded field projection from a literal format and byte evidence.
use super::*;
use crate::extension::literal;
use crate::stdlib::{Alphabet, Unit};

// A short integer emits nothing. Later fields can move left, but each
// fixed text directive always emits one string (possibly empty). Keep
// guaranteed arity separate from the type of each occupied position.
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
pub(super) fn fields(
    alphabet: &Alphabet,
    template: &str,
    bytes: Option<usize>,
    minimum: usize,
) -> Option<(Ty, Ty)> {
    let mut fmt = template.trim();
    if let Some(group) = fmt.strip_prefix('(').and_then(|s| s.strip_suffix(")*")) {
        if group.contains(['(', ')']) {
            return None;
        }
        let (_, Tuple(items)) = fields(alphabet, group, None, 0)? else {
            return None;
        };
        let [item] = items.as_slice() else {
            return None;
        };
        let item = item.defined();
        return Some((item.clone().nullable(), item.array()));
    }
    let mut pos = 0usize;
    let mut result = Projection::default();
    while !fmt.is_empty() {
        let code = fmt.chars().next()?;
        let field = alphabet.get(&code)?;
        fmt = &fmt[code.len_utf8()..];
        if field.endian && fmt.starts_with(['<', '>']) {
            fmt = &fmt[1..];
        }
        let rest = fmt.trim_start_matches(|c: char| c.is_ascii_digit());
        let count = if fmt == rest {
            1
        } else {
            fmt[..fmt.len() - rest.len()].parse::<usize>().ok()?
        };
        if rest == "*" && fmt == rest {
            match field.unit {
                Unit::Take(_) if result.slots.len() < 256 => {
                    result.push(field.ty.clone(), true);
                    break;
                }
                Unit::Repeat(width) if result.slots.is_empty() => {
                    let first = if minimum >= width {
                        field.ty.clone()
                    } else {
                        field.ty.clone().nullable()
                    };
                    return Some((first, field.ty.clone().array()));
                }
                _ => return None,
            }
        }
        fmt = rest.trim_start();
        match field.unit {
            Unit::Take(per_byte) => {
                if result.slots.len() >= 256 || count > i32::MAX as usize {
                    return None;
                }
                pos = pos.checked_add(count.div_ceil(per_byte))?;
                result.push(field.ty.clone(), true);
            }
            Unit::Repeat(width) => {
                if count > 256 - result.slots.len() {
                    return None;
                }
                for _ in 0..count {
                    let end = pos.checked_add(width)?;
                    if bytes.is_some_and(|n| end > n) {
                        break;
                    }
                    pos = end;
                    result.push(field.ty.clone(), minimum >= pos);
                }
            }
        }
    }
    Some(result.finish())
}
impl Check<'_> {
    pub(super) fn minimum_bytes(&self, input: Expr<'_>) -> usize {
        if let Some(&n) = self.body.tests.byte_bounds.get(&input.id()) {
            return n;
        }
        if input.kind() == "scalar"
            && let Some(slot) = self.env.get(&self.program.binding(input))
        {
            if let Some(relations::Shape::Text(s)) = slot.shape.as_deref()
                && s.is_ascii()
            {
                return s.len();
            }
            return slot.minimum_length();
        }
        literal(input).filter(|s| s.is_ascii()).map_or(0, str::len)
    }
}

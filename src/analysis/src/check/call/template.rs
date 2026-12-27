//! Scalar unpack returns the first field. List unpack can stop when
//! there are too few bytes. Repetition counts never allocate unbounded tuples.
use super::*;
use crate::extension::literal;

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
            if *prior == ty || matches!(prior, Union(_)) {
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

fn fields(template: &str, bytes: Option<usize>, minimum: usize) -> Option<(Ty, Ty)> {
    let mut fmt = template.trim();
    if let Some(group) = fmt.strip_prefix('(').and_then(|s| s.strip_suffix(")*")) {
        if group.contains(['(', ')']) {
            return None;
        }
        let (_, Tuple(fields)) = fields(group, None, 0)? else {
            return None;
        };
        if fields.len() != 1 {
            return None;
        }
        let item = fields[0].defined();
        return Some((item.clone().nullable(), item.array()));
    }
    let mut pos = 0usize;
    let mut result = Projection::default();
    while !fmt.is_empty() {
        let code = fmt.chars().next()?;
        fmt = &fmt[code.len_utf8()..];
        let width = match code {
            'c' | 'C' => 1,
            's' | 'S' | 'n' | 'v' => 2,
            'l' | 'L' | 'N' | 'V' => 4,
            'q' | 'Q' => 8,
            'a' | 'A' | 'Z' | 'h' | 'H' => 0,
            _ => return None,
        };
        if matches!(code, 's' | 'S' | 'l' | 'L' | 'q' | 'Q') && fmt.starts_with(['<', '>']) {
            fmt = &fmt[1..];
        }
        let rest = fmt.trim_start_matches(|c: char| c.is_ascii_digit());
        let count = if fmt == rest {
            1
        } else {
            fmt[..fmt.len() - rest.len()].parse::<usize>().ok()?
        };
        if rest == "*" && fmt == rest {
            if width == 0 && result.slots.len() < 256 {
                result.push(Str, true);
                break;
            }
            if !result.slots.is_empty() {
                return None;
            }
            return Some((
                if minimum >= width {
                    Int
                } else {
                    Int.nullable()
                },
                Int.array(),
            ));
        }
        fmt = rest.trim_start();
        if width == 0 {
            if result.slots.len() >= 256 || count > i32::MAX as usize {
                return None;
            }
            // Hex counts measure nibbles. Other strings consume at most
            // count bytes, regardless of trailing space or NUL trimming.
            let size = if matches!(code, 'h' | 'H') {
                count.div_ceil(2)
            } else {
                count
            };
            pos = pos.checked_add(size)?;
            result.push(Str, true);
        } else {
            if count > 256 - result.slots.len() {
                return None;
            }
            for _ in 0..count {
                // A short field consumes no bytes. A following narrower
                // directive may still succeed on the same suffix.
                let end = pos.checked_add(width)?;
                if bytes.is_some_and(|n| end > n) {
                    break;
                }
                pos = end;
                result.push(Int, minimum >= pos);
            }
        }
    }
    Some(result.finish())
}
impl Check<'_> {
    fn minimum_bytes(&self, input: Expr<'_>) -> usize {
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
        if input.get("function") == "substr"
            && self.lookup("substr").is_none()
            && let Some(args) = input.field("arguments")
            && let [source, start, size] = args.list().as_slice()
            && let (Some(start), Some(size)) = (
                aggregate::decimal_offset(start.text()),
                aggregate::decimal_offset(size.text()),
            )
            && start >= 0
            && size >= 0
        {
            return self
                .minimum_bytes(*source)
                .saturating_sub(start as usize)
                .min(size as usize);
        }
        literal(input).filter(|s| s.is_ascii()).map_or(0, str::len)
    }
    pub(super) fn binary_template(&mut self, site: Expr<'_>, name: &str, args: &[Expr<'_>]) -> Ty {
        let fmt = literal(args[0]);
        for &arg in args {
            self.list_value(arg);
        }
        if name == "pack" {
            self.observe(site, "pack", &Effects::label("Exn"));
            return Str;
        }
        let size = args
            .get(1)
            .copied()
            .and_then(literal)
            .filter(|s| s.is_ascii())
            .map(str::len);
        if args.len() <= 2
            && let Some((scalar, list)) =
                fmt.and_then(|f| fields(f, size, args.get(1).map_or(0, |v| self.minimum_bytes(*v))))
        {
            // When both projections contain exactly the same known field,
            // a single-result contract holds even in list context.
            if matches!(&list,Tuple(items) if items.len()==1 && items[0]==scalar && !matches!(scalar,Union(_)|Undef))
            {
                return scalar;
            }
            return builtins::contexts(scalar, list);
        }
        self.unknown_effect();
        self.out.emit(
            site.span(),
            "Unchecked",
            "unpack depends on a dynamic or unsupported layout",
        );
        builtins::contexts(Unknown, Unknown.array())
    }
}

//! Infer slots only for the shared literal subset of Perl and regex-syntax.
//! Unsupported constructs, interpolation and global matches have open arity.
use super::*;
use regex_syntax::hir::{Class, Hir, HirKind, Look};

// Use the parsed pattern for both captures and the entire subject.
// A sign alone or a zero-width digit repetition cannot justify arithmetic.
fn numeric_guard(tree: &Hir) -> Option<&'static str> {
    let HirKind::Concat(parts) = tree.kind() else {
        return None;
    };
    let [start, body @ .., end] = parts.as_slice() else {
        return None;
    };
    if !matches!(start.kind(), HirKind::Look(Look::Start))
        || !matches!(end.kind(), HirKind::Look(Look::End))
    {
        return None;
    }
    let digits = match body {
        [first, rest @ ..] if optional_sign(first) => rest,
        _ => body,
    };
    // A prefix match cannot prove that the rest of the text is numeric.
    let mut parts = digits.split(|h| matches!(h.kind(), HirKind::Literal(l) if &*l.0==b"."));
    if !digit_run(parts.next()?) {
        return None;
    }
    match parts.next() {
        None => Some("signed decimal"),
        Some(fraction) if digit_run(fraction) && parts.next().is_none() => Some("decimal fraction"),
        _ => None,
    }
}

fn digit_run(digits: &[Hir]) -> bool {
    digits.iter().all(decimal)
        && digits
            .iter()
            .any(|h| h.properties().minimum_len().is_some_and(|n| n > 0))
}

fn optional_sign(h: &Hir) -> bool {
    let HirKind::Repetition(r) = h.kind() else {
        return false;
    };
    r.min == 0
        && r.max == Some(1)
        && match r.sub.kind() {
            HirKind::Literal(l) => matches!(&*l.0, b"-" | b"+"),
            HirKind::Class(Class::Bytes(c)) => c
                .iter()
                .all(|r| r.start() == r.end() && matches!(r.start(), b'-' | b'+')),
            _ => false,
        }
}

pub(super) fn groups(expr: Expr<'_>) -> Option<Vec<Slot>> {
    let re = if expr.kind() == "match_regexp" {
        expr
    } else if expr.get("operator") == "=~" {
        expr.field("right")?
    } else {
        return None;
    };
    capture_slots(&literal_pattern(re)?)
}
fn capture_slots(tree: &Hir) -> Option<Vec<Slot>> {
    let mut slots = vec![];
    collect(tree, true, &mut slots);
    (!slots.is_empty() && slots.len() <= 128).then_some(slots)
}
fn literal_pattern(re: Expr<'_>) -> Option<Hir> {
    if re.kind() != "match_regexp" {
        return None;
    }
    let pattern = re.field("content")?;
    // Use the grammar's content span: a paired delimiter may itself
    // occur inside a quantifier. Never strip arbitrary trailing flags.
    let suffix = re.text().get(pattern.span().end - re.span().start..)?;
    let mut chars = suffix.chars();
    chars.next()?;
    if !matches!(chars.as_str(), "" | "s") {
        return None;
    }
    if pattern
        .children()
        .iter()
        .any(|n| n.kind() != "escape_sequence")
    {
        return None;
    }
    let hir = regex_syntax::ParserBuilder::new()
        .unicode(false)
        .utf8(false)
        .build()
        .parse(pattern.text())
        .ok()?;
    Some(hir)
}
// Numbered captures are dynamically scoped. A successful match replaces
// the previous set. Optional groups can be absent even on success.
pub(super) fn binding(key: &Binding) -> bool {
    matches!(key,Binding::Named(s) if s.strip_prefix('$').is_some_and(|raw|raw.parse::<u32>().is_ok_and(|i|i>0)))
}
fn collect(h: &Hir, required: bool, slots: &mut Vec<Slot>) {
    let all = match h.kind() {
        HirKind::Capture(c) => {
            let mut slot = Slot::implicit(if required { Str } else { Str.nullable() });
            slot.numeric = decimal(&c.sub);
            if slot.numeric {
                slot.relation = Relation::NumericIfNonempty;
            }
            // Capture indices follow opening parentheses, including nested groups.
            slots.push(slot);
            required
        }
        HirKind::Alternation(_) => false,
        HirKind::Repetition(r) => required && r.min > 0,
        _ => required,
    };
    for sub in h.kind().subs() {
        collect(sub, all, slots);
    }
}
fn decimal(h: &Hir) -> bool {
    match h.kind() {
        HirKind::Repetition(r) => decimal(&r.sub),
        HirKind::Capture(c) => decimal(&c.sub),
        HirKind::Class(Class::Bytes(c)) => c
            .iter()
            .all(|r| r.start().is_ascii_digit() && r.end().is_ascii_digit()),
        HirKind::Literal(l) => l.0.iter().all(u8::is_ascii_digit),
        HirKind::Concat(xs) | HirKind::Alternation(xs) => xs.iter().all(decimal),
        _ => false,
    }
}
impl Check<'_> {
    pub(super) fn invalidate_captures(&mut self) {
        self.env.retain(|k, _| !binding(k));
    }
    pub(super) fn capture_guard(&mut self, cond: Expr<'_>, truth: bool) {
        let re = match (cond.get("operator"), truth) {
            ("=~", true) | ("!~", false) => cond.field("right"),
            _ if truth && cond.kind() == "match_regexp" => Some(cond),
            _ => None,
        };
        if let Some(re) = re {
            self.invalidate_captures();
            let Some(tree) = literal_pattern(re) else {
                return;
            };
            if let Some(subject) = cond.field("left").filter(|v| v.kind() == "scalar")
                && let Some(slot) = self.env.get_mut(&self.program.binding(subject))
            {
                if let Some(guard) = numeric_guard(&tree) {
                    if self.body.params.positions.contains_key(&slot.def.start) {
                        self.out
                            .guarded_uses
                            .entry(slot.def.start)
                            .or_default()
                            .insert(guard.into());
                    }
                    slot.numeric = true;
                    slot.current = match &slot.current {
                        Unknown | Any => Num.join(Str),
                        Union(arms) => arms
                            .iter()
                            .filter(|t| matches!(t, Int | Num | Str | Bool))
                            .cloned()
                            .fold(Never, Ty::join),
                        t => t.defined(),
                    };
                } else if tree.properties().minimum_len().is_some_and(|len| len > 0)
                    && matches!(&slot.current,Union(arms) if arms.contains(&Undef))
                {
                    // Undef stringifies to empty text.
                    slot.current = slot.current.defined();
                }
            }
            if let Some(slots) = capture_slots(&tree) {
                for (i, slot) in slots.into_iter().enumerate() {
                    self.env
                        .insert(Binding::Named(format!("{}{}", "$", i + 1)), slot);
                }
            }
        }
    }
}

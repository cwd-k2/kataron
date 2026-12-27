//! Infer slots only for the shared literal subset of Perl and regex-syntax.
//! Unsupported constructs, interpolation and global matches have open arity.
use super::*;
use regex_syntax::hir::{Class, Hir, HirKind};

// Anchored decimal patterns establish numeric use, not an Int storage
// contract. Reject interpolation, modifiers, partial and empty matches.
pub(super) fn integer_guard(pattern: Expr<'_>) -> bool {
    let text = pattern.text();
    let Some(raw) = text
        .strip_prefix('m')
        .unwrap_or(text)
        .strip_prefix('/')
        .and_then(|s| s.strip_suffix('/'))
    else {
        return false;
    };
    let Some(body) = raw
        .strip_prefix('^')
        .or_else(|| raw.strip_prefix(r"\A"))
        .and_then(|s| s.strip_suffix('$').or_else(|| s.strip_suffix(r"\z")))
    else {
        return false;
    };
    let unsigned = ["-?", "[+-]?", "[-+]?", r"\-?"]
        .into_iter()
        .find_map(|sign| body.strip_prefix(sign))
        .unwrap_or(body);
    matches!(unsigned, r"\d+" | "[0-9]+")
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
            // undef stringifies to "". Only a successful match that must
            // consume input excludes undef. This says nothing about numbers.
            if tree.properties().minimum_len().is_some_and(|len| len > 0)
                && let Some(subject) = cond.field("left").filter(|v| v.kind() == "scalar")
                && let Some(slot) = self.env.get_mut(&self.program.binding(subject))
                && matches!(&slot.current,Union(arms) if arms.contains(&Undef))
            {
                slot.current = slot.current.defined();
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

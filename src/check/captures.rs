//! Infer slots only for the shared literal subset of Perl and regex-syntax.
//! Unsupported constructs, interpolation and global matches have open arity.
use super::Expr;
use regex_syntax::hir::{Class, Hir, HirKind};

// Anchored decimal patterns establish numeric use, not an Int storage
// contract. Reject interpolation, modifiers, partial and empty matches.
pub(super) fn integer_guard(pattern: Expr<'_>) -> bool {
    let Some(raw) = pattern
        .text()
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

pub(super) fn numeric(expr: Expr<'_>) -> Option<usize> {
    if expr.get("operator") != "=~" {
        return None;
    }
    let re = expr.field("right")?;
    if re.kind() != "match_regexp" || !re.text().ends_with('/') {
        return None;
    }
    let pattern = re.field("content")?;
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
    let mut count = 0;
    let mut stack = vec![&hir];
    while let Some(h) = stack.pop() {
        if let HirKind::Capture(c) = h.kind() {
            if !digits(&c.sub) {
                return None;
            }
            count += 1;
        }
        stack.extend(h.kind().subs());
    }
    (count > 0).then_some(count)
}

fn digits(h: &Hir) -> bool {
    match h.kind() {
        HirKind::Repetition(r) => digits(&r.sub),
        HirKind::Class(Class::Bytes(c)) => c.iter().all(|r| {
            r.start().is_ascii_digit() && r.end().is_ascii_digit()
                || r.start() == b'.' && r.end() == b'.'
        }),
        HirKind::Literal(bytes) => bytes.0.iter().all(u8::is_ascii_digit),
        HirKind::Concat(v) => v.iter().all(digits),
        _ => false,
    }
}

//! Parse a literal format against its declared alphabet. This layer has
//! no access to expression types, byte evidence, or inference state.
use super::{Alphabet, Field};

pub(crate) enum Count {
    Fixed(usize),
    Remaining,
}

pub(crate) enum Layout<'a> {
    RepeatGroup(&'a str),
    Fields(&'a str),
}

pub(crate) fn parse(text: &str) -> Option<Layout<'_>> {
    let fmt = text.trim();
    if let Some(group) = fmt.strip_prefix('(').and_then(|s| s.strip_suffix(")*")) {
        return (!group.contains(['(', ')'])).then_some(Layout::RepeatGroup(group));
    }
    Some(Layout::Fields(fmt))
}

pub(crate) fn next<'a>(alphabet: &'a Alphabet, fmt: &mut &str) -> Option<(&'a Field, Count)> {
    let code = fmt.chars().next()?;
    let field = alphabet.get(&code)?;
    let mut tail = &fmt[code.len_utf8()..];
    if field.endian && tail.starts_with(['<', '>']) {
        tail = &tail[1..];
    }
    if tail == "*" {
        *fmt = "";
        return Some((field, Count::Remaining));
    }
    let rest = tail.trim_start_matches(|c: char| c.is_ascii_digit());
    let count = if tail == rest {
        1
    } else {
        tail[..tail.len() - rest.len()].parse::<usize>().ok()?
    };
    *fmt = rest.trim_start();
    Some((field, Count::Fixed(count)))
}

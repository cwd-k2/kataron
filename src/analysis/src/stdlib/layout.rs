//! Parse a literal format against its declared alphabet. This layer has
//! no access to expression types, byte evidence, or inference state.
use super::{Alphabet, Field};
mod project;
pub(crate) use project::fields;

pub(crate) enum Count {
    Fixed(usize),
    Remaining,
}

pub(crate) enum Layout<'a> {
    RepeatGroup(&'a str),
    Fields(&'a str),
}

pub(crate) fn parse<'a>(alphabet: &Alphabet, text: &'a str) -> Option<Layout<'a>> {
    let fmt = text.trim();
    if let Some((rest, left, right)) = alphabet.grammar
        && let Some(group) = fmt
            .strip_prefix(left)
            .and_then(|s| s.strip_suffix(rest))
            .and_then(|s| s.strip_suffix(right))
    {
        return (!group.contains([left, right])).then_some(Layout::RepeatGroup(group));
    }
    Some(Layout::Fields(fmt))
}

impl Field {
    pub(crate) fn end(&self, position: usize, count: usize) -> Option<usize> {
        use crate::types::reduction::Value::Int;
        let input = [position, self.width, count]
            .into_iter()
            .map(|n| Int(isize::try_from(n).ok()))
            .collect();
        let Int(Some(n)) = self.format.advance.run(input).ok()? else {
            return None;
        };
        usize::try_from(n).ok().filter(|&end| end >= position)
    }
}

pub(crate) fn next<'a>(alphabet: &'a Alphabet, fmt: &mut &str) -> Option<(&'a Field, Count)> {
    let code = fmt.chars().next()?;
    let field = alphabet.fields.get(&code)?;
    let mut tail = &fmt[code.len_utf8()..];
    if tail.starts_with(|c: char| field.modifiers.contains(c)) {
        tail = &tail[1..];
    }
    if alphabet
        .grammar
        .is_some_and(|(c, _, _)| tail.strip_prefix(c) == Some(""))
    {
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

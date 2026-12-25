//! Narrow retries for ambiguous Perl tokens. Keep the source, positions
//! and grammar unchanged. Only accept a complete second parse.
use super::{Tree, parser};

pub(super) fn retry(text: &str, tree: &Tree) -> Option<Tree> {
    if !tree.root_node().has_error() {
        return None;
    }
    // A malformed regex tree can hide later statements from the parser.
    // Resolve lexical ambiguity before looking for imported block syntax.
    let mut masked = text.as_bytes().to_vec();
    let lexical = repair(text, tree, &mut masked, true);
    let current = lexical.as_ref().unwrap_or(tree);
    repair(text, current, &mut masked, false)
        .or(lexical)
        .filter(|t| !t.root_node().has_error())
}

fn repair(text: &str, tree: &Tree, masked: &mut [u8], lexical: bool) -> Option<Tree> {
    if !tree.root_node().has_error() {
        return None;
    }
    let mut changed = false;
    let mut todo = vec![tree.root_node()];
    let mut tries = None;
    while let Some(node) = todo.pop() {
        if !lexical
            && node.kind() == "use_statement"
            && node
                .child_by_field_name("module")
                .is_some_and(|m| text[m.byte_range()].split("::").last() == Some("Error"))
            && text[node.byte_range()].contains(":try")
        {
            tries = Some(node.end_byte());
        }
        if lexical
            && node.has_error()
            && matches!(node.kind(), "substitution_regexp" | "match_regexp")
        {
            extended(&text[node.byte_range()], node.end_byte(), masked);
        } else if lexical && node.is_error() {
            // A spurious interpolation may consume even the regex node.
            // Retry only the right operand of a visible match operator.
            let raw = &text[node.byte_range()];
            if let Some((_, tail)) = raw.split_once("=~").or_else(|| raw.split_once("!~")) {
                extended(tail.trim_start(), node.end_byte(), masked);
            }
        }
        // Error exports a block-taking "catch Class with { ... }".
        // Both blocks are parsed normally, including the handler body.
        if node.kind() == "try_statement" && tries.is_some_and(|start| start <= node.start_byte()) {
            for err in node
                .named_children(&mut node.walk())
                .filter(|c| c.is_error())
            {
                if err.prev_sibling().is_some_and(|s| s.kind() == "catch")
                    && node.child_by_field_name("catch_block").is_some()
                    && let [class, "with"] = text[err.byte_range()]
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .as_slice()
                    && class.split("::").all(|part| {
                        part.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                            && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    })
                {
                    changed = true;
                    masked[err.byte_range()].fill(b' ');
                }
            }
        }
        if node.has_error() {
            todo.extend(
                node.named_children(&mut node.walk())
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev(),
            );
        }
    }
    if !changed && (!lexical || masked == text.as_bytes()) {
        return None;
    }
    parser().parse(masked, None)
}

// A comment containing an apparent interpolation can swallow the actual
// delimiter. Only slash-delimited patterns with an explicit x flag qualify.
fn extended(raw: &str, end: usize, out: &mut [u8]) {
    let subst = raw.starts_with("s/");
    let Some(pattern) = raw.strip_prefix(if subst {
        "s/"
    } else if raw.starts_with("m/") {
        "m/"
    } else {
        "/"
    }) else {
        return;
    };
    let mut escaped = false;
    let mut class = false;
    let mut comment = false;
    let mut edits = vec![];
    for (i, c) in pattern.bytes().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if c == b'\\' {
            escaped = true;
            continue;
        }
        if c == b'/' {
            let Some(flags) = pattern[i + 1..].strip_prefix(if subst { "/" } else { "" }) else {
                return;
            };
            if flags
                .split(|c: char| !c.is_ascii_alphabetic())
                .next()
                .is_some_and(|s| s.contains('x'))
            {
                for at in edits {
                    out[at] = b'_';
                }
            }
            return;
        }
        if c == b'\n' {
            comment = false;
        }
        if comment {
            if matches!(c, b'@' | b'$') {
                edits.push(end - pattern.len() + i);
            }
        } else {
            match c {
                b'[' => class = true,
                b']' => class = false,
                b'#' if !class => comment = true,
                _ => {}
            }
        }
    }
}

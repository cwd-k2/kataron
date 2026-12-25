use super::{Contracts, contract, parser};
#[derive(Clone)]
pub(super) struct Surface {
    pub text: String,
    pub contracts: Contracts,
}

pub(super) fn parse(src: &str) -> Option<(tree_sitter::Tree, Surface)> {
    let lowered = contract::lower(src);
    if lowered.is_none() && !src.contains("Try::Tiny") {
        return None;
    }
    let (text, contracts) = lowered.unwrap_or_else(|| (src.to_owned(), Contracts::default()));
    let tree = parser().parse(&text, None)?;
    if tree.root_node().has_error() && text.contains("Try::Tiny") {
        if let Some(recovered) = imported_try(&text, &tree) {
            return Some((recovered, Surface { text, contracts }));
        }
    }
    Some((tree, Surface { text, contracts }))
}

// The native try statement cannot have a Perl statement modifier. Try::Tiny
// exports a block-taking function which can. Retry only actual parser anchors,
// preserving every byte offset and leaving the block to the same parser.
fn imported_try(src: &str, tree: &tree_sitter::Tree) -> Option<tree_sitter::Tree> {
    let root = tree.root_node();
    let mut walk = root.walk();
    let import = root.named_children(&mut walk).find(|n| {
        n.kind() == "use_statement"
            && n.child_by_field_name("module")
                .is_some_and(|m| &src[m.byte_range()] == "Try::Tiny")
            && !src[n.byte_range()].contains("()")
    })?;
    let mut todo = vec![root];
    let mut lowered = src.to_owned();
    while let Some(n) = todo.pop() {
        if n.end_byte() <= import.end_byte() {
            continue;
        }
        if n.kind() == "try_statement"
            && (n.has_error()
                || n.next_named_sibling()
                    .is_some_and(|v| v.is_error() || v.has_error()))
        {
            let at = n.start_byte();
            if src[at..].starts_with("try") {
                lowered.replace_range(at..at + 3, "do ");
            }
        }
        todo.extend(n.named_children(&mut n.walk()));
    }
    if lowered == src {
        return None;
    }
    parser()
        .parse(&lowered, None)
        .filter(|t| !t.root_node().has_error())
}

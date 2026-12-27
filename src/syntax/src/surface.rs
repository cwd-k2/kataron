mod policy;
use super::{Contracts, contract, parser};
use policy::TryScope;
pub use policy::retired_declaration;
#[derive(Clone)]
pub(super) struct Surface {
    pub text: String,
    pub contracts: Contracts,
    pub handlers: std::collections::BTreeSet<usize>,
}

pub(super) fn parse(src: &str) -> Option<(tree_sitter::Tree, Surface)> {
    let lowered = contract::lower(src);
    let recover = policy::needs_operand_recovery(src);
    if lowered.is_none() && !recover && !policy::has_handlers(src) {
        return None;
    }
    let (text, contracts) = lowered.unwrap_or_else(|| (src.to_owned(), Contracts::default()));
    let mut tree = parser().parse(&text, None)?;
    if recover && let Some(corrected) = hash_operands(&text, &tree) {
        tree = corrected;
    }
    let mut surface = Surface {
        text,
        contracts,
        handlers: Default::default(),
    };
    if tree.root_node().has_error()
        && policy::has_handlers(&surface.text)
        && let Some(recovered) = imported_try(&surface.text, &tree, &mut surface.handlers)
    {
        return Some((recovered, surface));
    }
    surface.handlers.clear();
    Some((tree, surface))
}

// The native try statement cannot have a Perl statement modifier. Try::Tiny
// exports a block-taking function which can. Retry only actual parser anchors,
// preserving every byte offset and leaving the block to the same parser.
fn imported_try(
    src: &str,
    tree: &tree_sitter::Tree,
    handlers: &mut std::collections::BTreeSet<usize>,
) -> Option<tree_sitter::Tree> {
    let mut todo = vec![(tree.root_node(), TryScope::default())];
    let mut lowered = src.to_owned();
    while let Some((n, mut scope)) = todo.pop() {
        if !n.has_error() && n.kind() != "try_statement" {
            continue;
        }
        for child in n.named_children(&mut n.walk()) {
            scope.observe(src, child);
            todo.push((child, scope));
        }
        if !scope.imported || scope.native {
            continue;
        }
        if n.kind() == "try_statement"
            && (n.has_error()
                || n.next_named_sibling()
                    .is_some_and(|v| v.is_error() || v.has_error()))
        {
            let at = n.start_byte();
            if !src[at..].starts_with("try")
                || n.child_by_field_name("catch_expr").is_some()
                || n.child_by_field_name("finally_block").is_some()
            {
                continue;
            }
            if n.child_by_field_name("catch_block").is_some() {
                if !scope.handler {
                    continue;
                }
                // Use equal-width grammar anchors solely to parse the two
                // blocks. The surface marks the pair before lowering to IR.
                let Some(token) = n.children(&mut n.walk()).find(|c| c.kind() == "catch") else {
                    continue;
                };
                if &src[token.byte_range()] != "catch" {
                    continue;
                }
                lowered.replace_range(token.byte_range(), "//do ");
                handlers.insert(token.start_byte());
            }
            lowered.replace_range(at..at + 3, "do ");
        }
    }
    if lowered == src {
        return None;
    }
    parser()
        .parse(&lowered, None)
        .filter(|t| !t.root_node().has_error())
}

// A qualified list operator can be parsed as a bareword followed by
// binary +. Remove only that operator in the parse buffer, keeping the
// original bytes and offsets for source, diagnostics and emission.
fn hash_operands(src: &str, tree: &tree_sitter::Tree) -> Option<tree_sitter::Tree> {
    let mut work = vec![tree.root_node()];
    let mut mask = None;
    while let Some(n) = work.pop() {
        work.extend(n.named_children(&mut n.walk()));
        if n.kind() == "binary_expression"
            && let (Some(left), Some(op), Some(right)) = (
                n.child_by_field_name("left"),
                n.child_by_field_name("operator"),
                n.child_by_field_name("right"),
            )
            && left.kind() == "bareword"
            && &src[op.byte_range()] == "+"
            && right.kind() == "anonymous_hash_expression"
            && policy::hash_operand(&src[left.byte_range()])
        {
            mask.get_or_insert_with(|| src.to_owned())
                .replace_range(op.byte_range(), " ");
        }
    }
    parser()
        .parse(mask?.as_str(), None)
        .filter(|t| !t.root_node().has_error() || tree.root_node().has_error())
}

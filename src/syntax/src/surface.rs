use super::{Contracts, contract, parser};
#[derive(Clone)]
pub(super) struct Surface {
    pub text: String,
    pub contracts: Contracts,
    pub handlers: std::collections::BTreeSet<usize>,
}

pub(super) fn parse(src: &str) -> Option<(tree_sitter::Tree, Surface)> {
    let lowered = contract::lower(src);
    if lowered.is_none() && !src.contains("Try::Tiny") {
        return None;
    }
    let (text, contracts) = lowered.unwrap_or_else(|| (src.to_owned(), Contracts::default()));
    let tree = parser().parse(&text, None)?;
    let mut surface = Surface {
        text,
        contracts,
        handlers: Default::default(),
    };
    if tree.root_node().has_error()
        && surface.text.contains("Try::Tiny")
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

/// Perl 5.40 bundles native try syntax. Resolve literal imports and feature
/// toggles in statement order without carrying settings out of a block.
#[derive(Clone, Copy, Default)]
struct TryScope {
    imported: bool,
    handler: bool,
    native: bool,
}
impl TryScope {
    fn observe(&mut self, src: &str, n: tree_sitter::Node<'_>) {
        if n.kind() == "use_version_statement" {
            if let Some(v) = n
                .child_by_field_name("version")
                .and_then(|node| super::PerlVersion::parse(&src[node.byte_range()]))
            {
                self.native = v >= super::PerlVersion::parse("v5.40").unwrap();
            }
            return;
        }
        if n.kind() != "use_statement" {
            return;
        }
        let Some(module) = n.child_by_field_name("module") else {
            return;
        };
        let name = &src[module.byte_range()];
        if !matches!(name, "feature" | "Try::Tiny") {
            return;
        }
        let enable = src[n.byte_range()].starts_with("use");
        let version = n.child_by_field_name("version");
        let args = n
            .named_children(&mut n.walk())
            .filter(|v| {
                v.start_byte() >= module.end_byte() && v.kind() != "comment" && Some(*v) != version
            })
            .collect::<Vec<_>>();
        let has = |word: &str| {
            args.iter().any(|v| {
                matches!(v.kind(), "string_literal" | "quoted_word_list")
                    && v.child_by_field_name("content").is_some_and(|body| {
                        src[body.byte_range()].split_whitespace().any(|w| w == word)
                    })
            })
        };
        match name {
            "feature" if has("try") => self.native = enable,
            "Try::Tiny" => {
                self.imported = enable && (args.is_empty() || has("try"));
                self.handler = enable && (args.is_empty() || has("catch"));
            }
            _ => (),
        }
    }
}

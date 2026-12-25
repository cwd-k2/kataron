//! Stream grammar captures over the already parsed buffer. Semantic
//! classification and symbol lookup are responsibilities of the consumer.
use super::{Document, Span};
use std::sync::LazyLock;
use tree_sitter::{Node, Query, QueryCursor, StreamingIterator};

// Reuse the capture rules shipped with the pinned Perl parser. Run them
// against the same lowered buffer as the tree, never a second parse.
static QUERY: LazyLock<Query> = LazyLock::new(|| {
    Query::new(
        &ts_parser_perl::LANGUAGE.into(),
        ts_parser_perl::HIGHLIGHTS_QUERY,
    )
    .expect("bundled Perl highlights match the pinned grammar")
});

pub struct Capture<'a> {
    pub tag: &'static str,
    pub text: &'a str,
    node: Node<'a>,
    source: &'a str,
}

impl<'a> Capture<'a> {
    pub fn span(&self) -> Span {
        self.node.byte_range()
    }
    pub fn kind(&self) -> &'static str {
        self.node.kind()
    }
    pub fn context(&self) -> &'static str {
        self.node.parent().map_or("", |n| n.kind())
    }
    pub fn is_parameter(&self) -> bool {
        self.node.parent().is_some_and(|p| {
            p.kind().ends_with("_parameter") && p.named_child(0) == Some(self.node)
        })
    }
    pub fn next_kind(&self) -> Option<&'static str> {
        self.node.next_sibling().map(|n| n.kind())
    }
    pub fn enclosing_function(&self) -> Option<&'a str> {
        let f = self
            .node
            .parent()?
            .parent()?
            .child_by_field_name("function")?;
        self.source.get(f.byte_range())
    }
}

impl Document {
    pub fn perl_captures<'a>(&'a self, mut emit: impl FnMut(Capture<'a>)) {
        let source = self
            .surface
            .as_ref()
            .map_or(self.text.as_str(), |s| s.text.as_str());
        let mut cursor = QueryCursor::new();
        let mut captures = cursor.captures(&QUERY, self.tree.root_node(), source.as_bytes());
        while let Some((m, i)) = captures.next() {
            let capture = m.captures[*i];
            let node = capture.node;
            let span = node.byte_range();
            // Ignore synthetic replacements such as a static declaration
            // represented by 0. The original annotation owns that site.
            if source.as_bytes().get(span.start) != self.text.as_bytes().get(span.start) {
                continue;
            }
            if let Some(text) = self.text.get(span) {
                emit(Capture {
                    tag: QUERY.capture_names()[capture.index as usize],
                    text,
                    node,
                    source,
                });
            }
        }
    }
}

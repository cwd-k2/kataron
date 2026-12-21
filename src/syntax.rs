use crate::{Report, Span};
use tree_sitter::{InputEdit, Node, Parser, Point, Tree};

#[derive(Clone)]
pub struct Document {
    pub text: String,
    tree: Tree,
    lines: Vec<usize>,
}
fn parser() -> Parser {
    let mut p = Parser::new();
    p.set_language(&ts_parser_perl::LANGUAGE.into())
        .expect("pinned Perl grammar ABI");
    p
}
fn lines(text: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .collect()
}
impl Document {
    pub fn new(text: String) -> Self {
        let tree = parser().parse(&text, None).expect("parser initialized");
        Self {
            lines: lines(&text),
            text,
            tree,
        }
    }
    fn point(&self, i: usize) -> Point {
        let row = self.lines.partition_point(|l| *l <= i) - 1;
        Point::new(row, i - self.lines[row])
    }
    pub fn position(&self, i: usize) -> (usize, usize) {
        let pt = self.point(i);
        (
            pt.row,
            self.text[self.lines[pt.row]..i].encode_utf16().count(),
        )
    }
    pub fn offset(&self, line: usize, col: usize) -> Option<usize> {
        let start = *self.lines.get(line)?;
        let end = self.lines.get(line + 1).copied().unwrap_or(self.text.len());
        let line = self.text[start..end].trim_end_matches(['\r', '\n']);
        let mut width = 0;
        for (i, c) in line.char_indices() {
            if width == col {
                return Some(i + start);
            }
            width += c.len_utf16();
            if width > col {
                return None;
            }
        }
        Some(start + line.len())
    }
    pub fn replace(&mut self, span: Span, replacement: &str) {
        let mut change = InputEdit {
            start_byte: span.start,
            old_end_byte: span.end,
            new_end_byte: span.start + replacement.len(),
            start_position: self.point(span.start),
            old_end_position: self.point(span.end),
            new_end_position: Point::default(),
        };
        self.text.replace_range(span, replacement);
        self.lines = lines(&self.text);
        change.new_end_position = self.point(change.new_end_byte);
        self.tree.edit(&change);
        self.tree = parser()
            .parse(&self.text, Some(&self.tree))
            .expect("parser initialized")
    }
    pub(crate) fn root(&self) -> Expr<'_> {
        Expr {
            node: self.tree.root_node(),
            src: &self.text,
        }
    }
}
#[derive(Clone, Copy)]
pub(crate) struct Expr<'a> {
    node: Node<'a>,
    src: &'a str,
}
impl<'a> Expr<'a> {
    pub fn kind(self) -> &'static str {
        self.node.kind()
    }
    pub fn text(self) -> &'a str {
        &self.src[self.span()]
    }
    pub fn span(self) -> Span {
        self.node.byte_range()
    }
    pub fn field(self, name: &str) -> Option<Self> {
        self.node
            .child_by_field_name(name)
            .map(|node| Self { node, ..self })
    }
    pub fn get(self, name: &str) -> &'a str {
        self.field(name).map(Self::text).unwrap_or("")
    }
    pub fn children(self) -> Vec<Self> {
        self.node
            .named_children(&mut self.node.walk())
            .filter(|n| !n.is_extra() || n.is_error())
            .map(|node| Self { node, ..self })
            .collect()
    }
    pub fn first(self) -> Option<Self> {
        self.children().into_iter().next()
    }
    pub fn child(self, k: &str) -> Option<Self> {
        self.children().into_iter().find(|n| n.kind() == k)
    }
    pub fn list(self) -> Vec<Self> {
        match self.kind() {
            "list_expression" => self.children(),
            "parenthesized_expression" => self.first().map_or_else(Vec::new, Self::list),
            _ => vec![self],
        }
    }
    pub fn annotation(self, out: &mut Report) -> Option<Self> {
        let mut annotation = None;
        for attr in self.field("attributes")?.children() {
            match attr.get("name") {
                "T" if annotation.is_none() => annotation = Some(attr),
                "T" => out.emit(attr.span(), "InvalidType", "duplicate type attribute"),
                "Sig" | "sig" => out.emit(
                    attr.span(),
                    if self.kind() == "variable_declaration" {
                        "InvalidType"
                    } else {
                        "InvalidSignature"
                    },
                    "removed type attribute, use :T(...)",
                ),
                _ => {}
            }
        }
        annotation
    }
    pub fn report_errors(self, out: &mut Report) {
        let mut todo = vec![self.node];
        while let Some(n) = todo.pop() {
            if n.is_error() || n.is_missing() {
                out.emit(
                    n.byte_range(),
                    "Syntax",
                    if n.is_missing() {
                        format!("expected {}", n.kind())
                    } else {
                        "incomplete or invalid Perl expression".into()
                    },
                );
            } else if n.has_error() {
                todo.extend(n.children(&mut n.walk()));
            }
        }
    }
}

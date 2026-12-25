mod contract;
mod editor;
mod fields;
pub mod highlight;
pub(crate) mod interface;
mod lexemes;
mod recover;
mod surface;
use crate::{Report, Span};
pub(crate) use contract::{Contracts, Header, variants};
use surface::Surface;
use tree_sitter::{InputEdit, Node, Parser, Point, Tree};

#[derive(Clone)]
pub struct Document {
    pub text: String,
    tree: Tree,
    recoded: bool,
    surface: Option<Surface>,
    lines: Vec<usize>,
    packages: std::sync::OnceLock<Vec<(usize, String)>>,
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
// An incremental parse must only reuse nodes from the exact source.
// Mark successful retries as surface adaptations, like lowered contracts.
fn parse_document(text: &str, old: Option<&Tree>) -> (Tree, Option<Surface>) {
    let (tree, surface) = match surface::parse(text) {
        Some((tree, s)) => (tree, Some(s)),
        None => (parser().parse(text, old).expect("parser initialized"), None),
    };
    if let Some(reparsed) = recover::retry(surface.as_ref().map_or(text, |s| &s.text), &tree) {
        let original = surface.unwrap_or_else(|| Surface {
            text: text.to_owned(),
            contracts: Contracts::default(),
        });
        return (reparsed, Some(original));
    }
    (tree, surface)
}
impl Document {
    /// Decode non-UTF-8 documentation only when Perl has stopped parsing
    /// code. A marker inside a string or heredoc is not a boundary.
    pub fn read(path: &std::path::Path) -> std::io::Result<Self> {
        match String::from_utf8(std::fs::read(path)?) {
            Ok(text) => Ok(Self::new(text)),
            Err(err) => {
                let first = err.utf8_error().valid_up_to();
                let bytes = err.as_bytes();
                let tree = parser().parse(bytes, None).expect("parser initialized");
                let root = tree.root_node();
                let marker = root.named_children(&mut root.walk()).find(|n| {
                    n.kind() == "eof_marker"
                        && n.end_byte() <= first
                        && &bytes[n.byte_range()] == b"__END__"
                });
                if let Some(marker) = marker {
                    let start = marker.end_byte();
                    let tail: String = bytes[start..].iter().copied().map(char::from).collect();
                    let encoding = tail
                        .lines()
                        .find_map(|line| line.strip_prefix("=encoding "));
                    if encoding.is_some_and(|s| {
                        let name = s.trim();
                        name.eq_ignore_ascii_case("ISO8859-1")
                            || name.eq_ignore_ascii_case("ISO-8859-1")
                    }) {
                        let mut text = std::str::from_utf8(&bytes[..start]).unwrap().to_owned();
                        text.push_str(&tail);
                        let mut doc = Self::new(text);
                        doc.recoded = true;
                        return Ok(doc);
                    }
                }
                Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    err.utf8_error(),
                ))
            }
        }
    }
    pub fn recoded(&self) -> bool {
        self.recoded
    }
    pub fn new(text: String) -> Self {
        let (tree, surface) = parse_document(&text, None);
        Self {
            tree,
            lines: lines(&text),
            packages: Default::default(),
            recoded: false,
            text,
            surface,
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
    pub fn extended(&self) -> bool {
        self.root()
            .contracts()
            .is_some_and(|s| !s.regions.is_empty())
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
        self.packages.take();
        self.lines = lines(&self.text);
        change.new_end_position = self.point(change.new_end_byte);
        let old = if self.surface.is_none() {
            self.tree.edit(&change);
            Some(&self.tree)
        } else {
            None
        };
        (self.tree, self.surface) = parse_document(&self.text, old);
    }
    pub(crate) fn root(&self) -> Expr<'_> {
        Expr {
            node: self.tree.root_node(),
            src: self.surface.as_ref().map_or(&self.text, |s| &s.text),
            surface: self.surface.as_ref(),
        }
    }
}
#[derive(Clone, Copy)]
pub(crate) struct Expr<'a> {
    node: Node<'a>,
    src: &'a str,
    surface: Option<&'a Surface>,
}
// Keep index, slice, guard and splice projections consistent. A leading
// zero can select Perl octal syntax, so do not treat it as decimal.
pub(crate) fn decimal_offset(text: &str) -> Option<isize> {
    let digits = text.trim_start_matches(['-', '+']);
    if digits.len() > 1 && digits.starts_with('0') {
        return None;
    }
    text.parse().ok()
}

impl<'a> Expr<'a> {
    // The container variable in $_[i] refers to @_, unlike $_->[i].
    pub(crate) fn argument_index(self) -> Option<usize> {
        if self.kind() != "array_element_expression" {
            return None;
        }
        let base = self.first()?;
        if base.kind() != "container_variable" || base.text() != "$_" {
            return None;
        }
        usize::try_from(decimal_offset(self.get("index"))?).ok()
    }

    pub(crate) fn id(self) -> usize {
        self.node.id()
    }
    pub fn kind(self) -> &'static str {
        self.node.kind()
    }
    pub fn text(self) -> &'a str {
        &self.src[self.node.byte_range()]
    }
    pub fn span(self) -> Span {
        self.node.byte_range()
    }
    pub fn contracts(self) -> Option<&'a Contracts> {
        self.surface.map(|s| &s.contracts)
    }
    pub fn header(self) -> Option<&'a Header> {
        if !matches!(
            self.kind(),
            "subroutine_declaration_statement" | "anonymous_subroutine_expression"
        ) {
            return None;
        }
        self.contracts()?.subs.get(&self.span().start)
    }
    pub fn contract(self) -> Option<&'a str> {
        self.contracts()?
            .variables
            .get(&self.span().start)
            .map(String::as_str)
    }
    pub fn declaration(self) -> bool {
        self.contracts()
            .is_some_and(|s| s.terms.contains_key(&self.span().start))
    }
    // Perl's implicit shift/pop target depends on lexical enclosure.
    // Nested package blocks and anonymous subs need no indexed function.
    pub(crate) fn inside_subroutine(self) -> bool {
        std::iter::successors(self.node.parent(), |n| n.parent()).any(|n| {
            matches!(
                n.kind(),
                "subroutine_declaration_statement" | "anonymous_subroutine_expression"
            )
        })
    }
    /// File scope and unconditional package blocks. A scoped package
    /// restores imports and lexicals on exit. Do not descend into arbitrary
    /// control flow, callbacks, or generated strings.
    pub(crate) fn package_block(self) -> bool {
        self.kind() == "block_statement"
            && self.children().iter().any(|n| {
                matches!(
                    n.kind(),
                    "package_statement" | "subroutine_declaration_statement"
                )
            })
    }
    pub(crate) fn module_items(self) -> Vec<(&'a str, Self)> {
        let mut pkg = "main";
        let mut out = vec![];
        for item in self.children() {
            let mut local = pkg;
            let nested = item.package_block();
            for stmt in if nested { item.children() } else { vec![item] } {
                if stmt.kind() == "package_statement" && stmt.child("block").is_none() {
                    local = stmt.get("name");
                }
                out.push((local, stmt));
            }
            if !nested {
                pkg = local;
            }
        }
        out
    }
    pub fn top_level(self) -> bool {
        self.node.parent().is_some_and(|n| n.parent().is_none())
    }
    pub fn declaration_candidates(self) -> Vec<Self> {
        if self
            .contracts()
            .is_some_and(|c| !c.regions.is_empty() || !c.terms.is_empty())
        {
            self.statements()
        } else {
            self.children()
        }
    }
    /// Walk statements in source order, including compile-time declarations
    /// in blocks. An explicit stack keeps deeply nested editor input safe.
    pub fn statements(self) -> Vec<Self> {
        let mut pending = vec![self];
        let mut stmts = vec![];
        while let Some(node) = pending.pop() {
            if node.kind().ends_with("_statement") {
                stmts.push(node);
            }
            if node.node.named_child_count() > 0 {
                pending.extend(node.children().into_iter().rev());
            }
        }
        stmts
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
    fn valid_import_flags(self) -> bool {
        let valid = |s: &str| matches!(s, ":check" | ":runtime");
        self.children()
            .into_iter()
            .skip(1)
            .flat_map(Expr::list)
            .all(|arg| match arg.kind() {
                "quoted_word_list" => arg.get("content").split_whitespace().all(valid),
                "string_literal" | "interpolated_string_literal" => valid(arg.get("content")),
                _ => false,
            })
    }
    pub fn report_errors(self, out: &mut Report) {
        let mut todo = vec![self.node];
        while let Some(n) = todo.pop() {
            let item = Self { node: n, ..self };
            if n.kind() == "attribute" {
                let key = item.get("name");
                if key == "T" || key.starts_with("Kataron") {
                    out.emit(
                        item.span(),
                        "Syntax",
                        "use inline parameter and result types",
                    );
                }
            }
            if n.kind() == "use_statement"
                && item.get("module") == "Kataron"
                && !item.valid_import_flags()
            {
                out.emit(
                    item.span(),
                    "Syntax",
                    "expected literal Kataron flags :check or :runtime",
                );
            }
            if n.is_error() || n.is_missing() {
                out.emit(
                    Self { node: n, ..self }.span(),
                    "Syntax",
                    if n.is_missing() {
                        format!("expected {}", n.kind())
                    } else {
                        "incomplete or invalid Perl expression".into()
                    },
                );
            } else if n.has_error() || n.named_child_count() > 0 {
                todo.extend(n.children(&mut n.walk()));
            }
        }
    }
}

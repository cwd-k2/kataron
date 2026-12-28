mod captures;
mod contract;
mod editor;
#[allow(unsafe_code)]
mod scanner;
pub use captures::Capture;
mod lexemes;
pub mod literal_rules;
mod recover;
mod surface;
pub use surface::retired_declaration;
mod version;
pub use version::Version as PerlVersion;
pub type Span = std::ops::Range<usize>;
pub use contract::{Contracts, Header};
pub use lexemes::Part;

use surface::Surface;
use tree_sitter::{InputEdit, Node, Parser, Point, Tree};

#[derive(Clone)]
pub struct Document(std::sync::Arc<Revision>);
impl std::ops::Deref for Document {
    type Target = Revision;
    fn deref(&self) -> &Revision {
        &self.0
    }
}
#[derive(Clone)]
pub struct Revision {
    pub text: String,
    tree: Tree,
    recoded: bool,
    surface: Option<Surface>,
    lines: Vec<usize>,
    packages: std::sync::OnceLock<Vec<(usize, String)>>,
}
impl Revision {
    fn point(&self, i: usize) -> Point {
        let row = self.lines.partition_point(|l| *l <= i) - 1;
        Point::new(row, i - self.lines[row])
    }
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
            handlers: Default::default(),
        });
        return (reparsed, Some(original));
    }
    (tree, surface)
}
impl Document {
    /// Decode non-UTF-8 documentation only when Perl has stopped parsing
    /// code. A marker inside a string or heredoc is not a boundary.
    pub fn from_bytes(bytes: Vec<u8>) -> std::io::Result<Self> {
        match String::from_utf8(bytes) {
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
                        std::sync::Arc::make_mut(&mut doc.0).recoded = true;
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
        Self(std::sync::Arc::new(Revision {
            tree,
            lines: lines(&text),
            packages: Default::default(),
            recoded: false,
            text,
            surface,
        }))
    }
    pub fn same_revision(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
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
        let revision = std::sync::Arc::make_mut(&mut self.0);
        revision.text.replace_range(span, replacement);
        revision.packages.take();
        revision.lines = lines(&revision.text);
        change.new_end_position = revision.point(change.new_end_byte);
        let old = if revision.surface.is_none() {
            revision.tree.edit(&change);
            Some(&revision.tree)
        } else {
            None
        };
        (revision.tree, revision.surface) = parse_document(&revision.text, old);
    }
    /// Recovery at EOF can turn an unfinished quote into a spurious marker.
    pub fn ends_at_marker(&self, offset: usize) -> bool {
        let root = self.tree.root_node();
        let Some(marker) = root
            .named_children(&mut root.walk())
            .find(|node| node.kind() == "eof_marker" && node.start_byte() == offset)
        else {
            return false;
        };
        // The Perl grammar represents an unfinished quote as a valid
        // named leaf, even when the enclosing tree has no syntax errors.
        let mut last = marker.prev_named_sibling();
        while let Some(node) = last {
            if node.kind().starts_with("unterminated_") || node.is_missing() || node.is_error() {
                return false;
            }
            last = node
                .named_child_count()
                .checked_sub(1)
                .and_then(|i| node.named_child(i));
        }
        true
    }

    pub fn root(&self) -> Expr<'_> {
        Expr {
            node: self.tree.root_node(),
            src: self.surface.as_ref().map_or(&self.text, |s| &s.text),
            surface: self.surface.as_ref(),
        }
    }
}
#[derive(Clone, Copy)]
pub struct Expr<'a> {
    node: Node<'a>,
    src: &'a str,
    surface: Option<&'a Surface>,
}
/// A signed integer in a Perl expression. Refuse ambiguous spellings and
/// out-of-range values rather than comparing a rounded or partial literal.
pub fn integer_literal(text: &str) -> Option<isize> {
    let (negative, digits) = if let Some(s) = text.strip_prefix('-') {
        (true, s)
    } else {
        (false, text.strip_prefix('+').unwrap_or(text))
    };
    if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let radix = if digits.starts_with('0') { 8 } else { 10 };
    let n = isize::from_str_radix(digits, radix).ok()?;
    Some(if negative { -n } else { n })
}

// Keep index, slice, guard and splice projections consistent. A leading
// zero can select Perl octal syntax, so do not treat it as decimal.
pub fn decimal_offset(text: &str) -> Option<isize> {
    let digits = text.trim_start_matches(['-', '+']);
    if digits.len() > 1 && digits.starts_with('0') {
        return None;
    }
    text.parse().ok()
}

impl<'a> Expr<'a> {
    // The container variable in $_[i] refers to @_, unlike $_->[i].
    pub fn argument_index(self) -> Option<usize> {
        if self.kind() != "array_element_expression" {
            return None;
        }
        let base = self.first()?;
        if base.kind() != "container_variable" || base.text() != "$_" {
            return None;
        }
        usize::try_from(decimal_offset(self.get("index"))?).ok()
    }

    pub fn id(self) -> usize {
        self.node.id()
    }
    pub fn kind(self) -> &'static str {
        match self.node.kind() {
            "binary_expression"
                if self.surface.is_some_and(|s| {
                    !s.handlers.is_empty()
                        && self
                            .node
                            .child_by_field_name("operator")
                            .is_some_and(|op| s.handlers.contains(&op.start_byte()))
                }) =>
            {
                "caught_callback_expression"
            }
            "class_statement" => "package_statement",
            "method_declaration_statement" => "subroutine_declaration_statement",
            other => other,
        }
    }

    /// Inspect the literal inside Perl's disambiguating `+{...}`.
    /// Keep the original expression for edits and diagnostics. Other unary
    /// expressions, including plus applied to a list, retain their shape.
    pub fn without_hashref_plus(self) -> Self {
        if self.kind() == "unary_expression"
            && self.get("operator") == "+"
            && let Some(inner) = self.first()
            && inner.kind() == "anonymous_hash_expression"
        {
            return inner;
        }
        self
    }

    pub fn native_class(self) -> bool {
        self.node.kind() == "class_statement"
    }
    /// Return the declared field, independently of an optional initializer.
    pub fn native_field(self) -> Option<Self> {
        let decl = self.field("left").unwrap_or(self);
        if decl.kind() == "variable_declaration"
            && decl.text().split_whitespace().next() == Some("field")
        {
            decl.child("scalar")
        } else {
            None
        }
    }
    pub fn returns_receiver(self) -> bool {
        self.header().is_some_and(Header::returns_receiver)
    }
    pub fn native_method(self) -> bool {
        self.node.kind() == "method_declaration_statement"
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
    /// The nearest statement list enclosing a static declaration. Package
    /// bodies and top-level compilation phases contribute module items.
    pub fn lexical_block(self) -> Option<Span> {
        for node in std::iter::successors(self.node.parent(), |n| n.parent()) {
            if node.kind() == "block_statement" {
                return Some(node.byte_range());
            }
            if node.kind() == "block" {
                let parent = node.parent()?;
                if matches!(parent.kind(), "package_statement" | "class_statement")
                    || (parent.kind() == "phaser_statement" && parent.parent()?.parent().is_none())
                {
                    return None;
                }
                return Some(node.byte_range());
            }
        }
        None
    }
    // Perl's implicit shift/pop target depends on lexical enclosure.
    // Nested package blocks and anonymous subs need no indexed function.
    pub fn inside_subroutine(self) -> bool {
        std::iter::successors(self.node.parent(), |n| n.parent()).any(|n| {
            matches!(
                n.kind(),
                "subroutine_declaration_statement"
                    | "method_declaration_statement"
                    | "anonymous_subroutine_expression"
            )
        })
    }
    /// File scope and unconditional package blocks. A scoped package
    /// restores imports and lexicals on exit. Do not descend into arbitrary
    /// control flow, callbacks, or generated strings.
    pub fn package_block(self) -> bool {
        self.kind() == "block_statement"
            && self.children().iter().any(|n| {
                matches!(
                    n.kind(),
                    "package_statement" | "subroutine_declaration_statement"
                )
            })
    }
    pub fn module_items(self) -> Vec<(&'a str, Self)> {
        let mut pkg = "main";
        let mut out = vec![];
        for item in self.children() {
            let mut local = pkg;
            let nested = item.package_block();
            for stmt in if nested { item.children() } else { vec![item] } {
                if stmt.kind() == "package_statement" && stmt.child("block").is_none() {
                    local = stmt.get("name");
                }
                if stmt.kind() == "package_statement"
                    && let Some(block) = stmt.child("block")
                {
                    let name = stmt.get("name");
                    out.push((name, stmt));
                    out.extend(block.children().into_iter().map(|n| (name, n)));
                } else {
                    out.push((local, stmt));
                }
            }
            if !nested {
                pkg = local;
            }
        }
        out
    }
    /// Resolve a lexical last/next/redo. Statement modifiers, including
    /// do-while, are not targets. Never cross a routine boundary or guess
    /// a computed label.
    pub fn loop_target(self) -> Option<usize> {
        let label = match self.first() {
            Some(n) if n.kind() == "label" => Some(n.text()),
            None => None,
            _ => return None,
        };
        for node in std::iter::successors(self.node.parent(), |n| n.parent()) {
            match node.kind() {
                "subroutine_declaration_statement"
                | "method_declaration_statement"
                | "anonymous_subroutine_expression" => break,
                "loop_statement" | "for_statement" | "cstyle_for_statement" | "block_statement" => {
                    if let Some(name) = label {
                        let Some(parent) = node.parent().filter(|p| p.kind() == "statement_label")
                        else {
                            continue;
                        };
                        if (Self {
                            node: parent,
                            ..self
                        })
                        .get("label")
                            != name
                        {
                            continue;
                        }
                    }
                    return Some(node.id());
                }
                _ => (),
            }
        }
        None
    }

    pub fn top_level(self) -> bool {
        self.node.parent().is_some_and(|n| n.parent().is_none())
    }
    /// Only an immediately preceding expression in the same statement
    /// list can supply transient evidence for this branch condition.
    pub fn preceding_expression(self) -> Option<Self> {
        let branch = self.node.parent()?;
        if branch.child_by_field_name("condition")? != self.node {
            return None;
        }
        let stmt = match branch.kind() {
            "conditional_statement" => branch,
            "postfix_conditional_expression"
                if branch.parent()?.kind() == "expression_statement" =>
            {
                branch.parent()?
            }
            _ => return None,
        };
        let prev = stmt.prev_named_sibling()?;
        if prev.kind() != "expression_statement" || prev.named_child_count() != 1 {
            return None;
        }
        Some(Self {
            node: prev.named_child(0)?,
            ..self
        })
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
    /// Literal lexical imports preceding this expression, from the innermost
    /// statement list outwards. A load without import leaves the hints alone.
    pub fn kataron_keyword_call(self) -> bool {
        let Some(function) = self.field("function") else {
            return false;
        };
        if !self.src[function.span().end..self.span().end]
            .trim_start()
            .starts_with('(')
        {
            return false;
        }
        let mut site = self.node;
        while let Some(parent) = site.parent() {
            if matches!(parent.kind(), "source_file" | "block" | "block_statement") {
                let mut prev = site.prev_named_sibling();
                while let Some(node) = prev {
                    let stmt = Self { node, ..self };
                    if node.kind() == "use_statement"
                        && stmt.get("module") == "Kataron"
                        && stmt.child("stub_expression").is_none()
                    {
                        return stmt.text().starts_with("use");
                    }
                    prev = node.prev_named_sibling();
                }
            }
            site = parent;
        }
        false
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
    pub fn report_errors(self, mut emit: impl FnMut(Span, &str)) {
        let mut todo = vec![self.node];
        while let Some(n) = todo.pop() {
            let item = Self { node: n, ..self };
            if n.kind() == "attribute" {
                let key = item.get("name");
                if key == "T" || key.starts_with("Kataron") {
                    emit(item.span(), "use inline parameter and result types");
                }
            }
            if n.kind() == "use_statement"
                && item.get("module") == "Kataron"
                && !item.valid_import_flags()
            {
                emit(
                    item.span(),
                    "expected literal Kataron flags :check or :runtime",
                );
            }
            if n.is_error() || n.is_missing() {
                emit(
                    Self { node: n, ..self }.span(),
                    &if n.is_missing() {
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

#[test]
fn source_boundary_ignores_incomplete_quoted_text() {
    for text in [
        "my $s = q{\n__END__\n",
        "my $s = '\n__END__\n",
        "my $s = <<TXT;\n__END__\n",
    ] {
        let doc = Document::new(text.to_owned());
        assert!(!doc.ends_at_marker(text.find("__END__").unwrap()));
    }
    let text = "my $s = q{\n__END__\n};\n__DATA__\n";
    assert!(Document::new(text.to_owned()).ends_at_marker(text.find("__DATA__").unwrap()));
}

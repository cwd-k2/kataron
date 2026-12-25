use super::{Bindings, Document, Highlight, Kind::*};
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};
use tree_sitter::{Query, QueryCursor, StreamingIterator};

// Reuse the capture rules shipped with the pinned Perl parser. Run them
// against the same lowered buffer as the tree, never a second parse.
static QUERY: LazyLock<Query> = LazyLock::new(|| {
    Query::new(
        &ts_parser_perl::LANGUAGE.into(),
        ts_parser_perl::HIGHLIGHTS_QUERY,
    )
    .expect("bundled Perl highlights match the pinned grammar")
});

// Interpolations may have no expression symbol. Track declarations in
// source order and reuse the checker's lexical scope boundaries.
#[derive(Default)]
struct Locals<'a> {
    parameters: HashSet<usize>,
    sites: HashMap<&'a str, Vec<usize>>,
}

impl<'a> Locals<'a> {
    fn variable(
        &mut self,
        bindings: &Bindings<'_>,
        node: tree_sitter::Node<'_>,
        text: &'a str,
    ) -> Option<Highlight> {
        // Aggregate captures may cover an entire nested access.
        if !matches!(
            node.kind(),
            "array" | "hash" | "scalar" | "container_variable" | "arraylen" | "glob" | "filehandle"
        ) {
            return None;
        }
        let span = node.byte_range();
        let parent = node.parent()?;
        let param = parent.kind().ends_with("_parameter") && parent.named_child(0) == Some(node);
        if param {
            self.parameters.insert(span.start);
        }
        let symbol = bindings.at(&span);
        let declaration = param
            || parent.kind() == "variable_declaration"
            || symbol.is_some_and(|s| s.declaration);
        if declaration {
            self.sites.entry(text).or_default().push(span.start);
        }
        let binding = symbol.map(|s| s.def.span.start).or_else(|| {
            let sites = self.sites.get_mut(text)?;
            while sites.last().is_some_and(|pos| {
                bindings
                    .report
                    .scopes
                    .get(pos)
                    .is_some_and(|scope| scope.end <= span.start)
            }) {
                sites.pop();
            }
            sites.last().copied()
        });
        let kind = if param || binding.is_some_and(|pos| self.parameters.contains(&pos)) {
            Parameter
        } else {
            Variable
        };
        Some(Highlight {
            span,
            kind,
            declaration,
            builtin: false,
        })
    }
}

pub(super) fn collect(doc: &Document, bindings: &Bindings<'_>, out: &mut Vec<Highlight>) {
    let source = doc
        .surface
        .as_ref()
        .map_or(doc.text.as_str(), |s| s.text.as_str());
    let mut locals = Locals::default();
    let mut cursor = QueryCursor::new();
    let mut captures = cursor.captures(&QUERY, doc.tree.root_node(), source.as_bytes());
    while let Some((m, i)) = captures.next() {
        let capture = m.captures[*i];
        let tag = QUERY.capture_names()[capture.index as usize];
        let node = capture.node;
        let span = node.byte_range();
        // A static declaration is represented by a synthetic 0 in the
        // parser buffer. Only its original annotation may color that site.
        if source.as_bytes().get(span.start) != doc.text.as_bytes().get(span.start) {
            continue;
        }
        let Some(text) = doc.text.get(span.clone()) else {
            continue;
        };
        let parent = node.parent();
        let context = parent.map_or("", |n| n.kind());
        let mut declaration = false;
        let mut builtin = false;
        let kind = match tag {
            "keyword" | "include" | "repeat" | "conditional" | "exception" | "keyword.return"
            | "keyword.phaser" | "keyword.function" => Keyword,
            "conditional.ternary" | "keyword.operator" | "operator" => Operator,
            "punctuation.delimiter" if matches!(text, "=>" | "->") => Operator,
            "number" => Number,
            "text" | "comment" => Comment,
            "preproc" if node.kind() == "eof_marker" => Keyword,
            "label"
                if matches!(
                    node.kind(),
                    "heredoc_token" | "command_heredoc_token" | "heredoc_end"
                ) =>
            {
                String
            }
            "string.regex" => Regexp,
            "string"
                if (context == "hash_element_expression"
                    || node.next_sibling().is_some_and(|n| n.kind() == "=>"))
                    && matches!(
                        node.kind(),
                        "string_literal" | "interpolated_string_literal"
                    )
                    && !text.contains(['$', '@', '\\']) =>
            {
                Property
            }
            "string" => String,
            "type" => {
                declaration = matches!(context, "package_statement" | "class_statement");
                Namespace
            }
            "method" | "method.call" => {
                declaration = context == "method_declaration_statement";
                Method
            }
            "function" | "function.call" | "function.builtin" => {
                declaration = context == "subroutine_declaration_statement";
                let symbol = bindings.at(&span);
                builtin = tag == "function.builtin" && symbol.is_none();
                if matches!(text, "match" | "decide" | "resolve" | "validate") && symbol.is_none() {
                    Keyword
                } else if symbol.is_some_and(|s| {
                    bindings.report.constructors.get(&s.def.span.start) == Some(&s.def)
                }) {
                    EnumMember
                } else {
                    Function
                }
            }
            "variable.array" | "variable.hash" | "variable.scalar" | "variable.builtin"
            | "variable" => {
                out.extend(locals.variable(bindings, node, text));
                continue;
            }
            "string.special"
                if parent.and_then(|list| list.parent()).is_some_and(|call| {
                    call.child_by_field_name("function")
                        .is_some_and(|f| &source[f.byte_range()] == "match")
                }) =>
            {
                EnumMember
            }
            "string.special" => Property,
            "constant" => Variable,
            _ => continue,
        };
        let mut site = span;
        if matches!(kind, Function | EnumMember)
            && let Some((pkg, name)) = text.rsplit_once("::")
            && !pkg.is_empty()
            && !name.is_empty()
        {
            out.push(Highlight::new(
                site.start..site.start + pkg.len(),
                Namespace,
            ));
            site.start = site.end - name.len();
        }
        out.push(Highlight {
            span: site,
            kind,
            declaration,
            builtin,
        });
    }
}

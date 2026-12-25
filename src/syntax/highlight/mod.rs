//! Source-oriented editor classifications. The checker supplies binding
//! identities, the Perl grammar supplies syntax, and the client picks colors.
mod annotations;
mod perl;

use super::Document;
use crate::{Report, Span, Symbol, types::Ty};
use std::collections::HashMap;

macro_rules! kinds {
    ($($kind:ident),+) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
        #[serde(rename_all = "camelCase")]
        pub enum Kind { $($kind),+ }
        impl Kind {
            pub const ALL: &'static [Self] = &[$(Self::$kind),+];
        }
    };
}

kinds!(
    Keyword,
    Type,
    TypeParameter,
    Namespace,
    Function,
    Method,
    Parameter,
    Variable,
    Property,
    EnumMember,
    Operator,
    Number,
    String,
    Regexp,
    Comment
);

#[derive(Clone, Debug)]
pub struct Highlight {
    pub span: Span,
    pub kind: Kind,
    pub declaration: bool,
    pub builtin: bool,
}

impl Highlight {
    fn new(span: Span, kind: Kind) -> Self {
        Self {
            span,
            kind,
            declaration: false,
            builtin: false,
        }
    }
}

struct Bindings<'a> {
    symbols: HashMap<usize, &'a Symbol>,
    report: &'a Report,
}

impl Bindings<'_> {
    fn at(&self, span: &Span) -> Option<&Symbol> {
        self.symbols
            .get(&span.start)
            .copied()
            .filter(|s| s.span == *span)
    }
}

impl Document {
    pub fn highlights(&self, report: &Report) -> Vec<Highlight> {
        let bindings = Bindings {
            symbols: report.symbols.iter().map(|s| (s.span.start, s)).collect(),
            report,
        };
        let mut tokens = vec![];
        annotations::collect(self, &bindings, &mut tokens);
        perl::collect(self, &bindings, &mut tokens);
        flatten(tokens)
    }
}

// Captures are nested (e.g. a variable inside a double-quoted string).
// Emit disjoint ranges, resuming each outer style after its children.
// Exact ties are won by the later, more specific classification.
fn flatten(mut tokens: Vec<Highlight>) -> Vec<Highlight> {
    tokens.sort_by_key(|t| (t.span.start, std::cmp::Reverse(t.span.end)));
    let mut out = Vec::with_capacity(tokens.len());
    let mut stack: Vec<Highlight> = Vec::new();
    for token in tokens {
        if token.span.is_empty() {
            continue;
        }
        while stack.last().is_some_and(|p| p.span.end <= token.span.start) {
            let finished = stack.pop().unwrap();
            if !finished.span.is_empty() {
                out.push(finished);
            }
        }
        if let Some(parent) = stack.last_mut() {
            if parent.span.start < token.span.start {
                out.push(Highlight {
                    span: parent.span.start..token.span.start,
                    ..*parent
                });
            }
            parent.span.start = parent.span.start.max(token.span.end);
        }
        stack.push(token);
    }
    out.extend(stack.into_iter().rev().filter(|t| !t.span.is_empty()));
    out
}

//! Semantic analysis shared by kataron-check and kataron-lsp.
mod check;
mod extension;
mod index;
mod ir;
mod obligation;
pub mod rules;
mod runtime;
pub mod signature;
pub use runtime::RuntimeProof;
mod subtype;
mod syntax;
pub mod types;
pub mod workspace;
use std::{collections::BTreeMap, ops::Range};
pub use syntax::Document;
use types::Ty;
pub use workspace::Workspace;
pub type Span = Range<usize>;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    pub file: String,
    pub span: Span,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Symbol {
    pub name: String,
    pub ty: Ty,
    pub span: Span,
    pub def: Location,
    pub declaration: bool,
}
impl Symbol {
    pub fn notation(&self) -> String {
        match (&self.ty, self.name.chars().next()) {
            (Ty::Array(t), Some('@')) => format!("Array<{}>", t.notation()),
            (Ty::Hash(t), Some('%')) => format!("Hash<{}>", t.notation()),
            _ => self.ty.notation(),
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    pub span: Span,
    pub code: &'static str,
    pub message: String,
}
#[derive(Default, Debug)]
pub struct Report {
    /// Function bodies successfully linked to Perl OP/PAD instructions.
    pub compiled: Vec<String>,
    pending: Vec<obligation::Obligation>,
    pub evidence: Vec<Evidence>,
    pub issues: Vec<Diagnostic>,
    // Storage bounds belong to declarations. The flow environment holds
    // only the current type of each visible binding.
    pub(crate) storage: BTreeMap<usize, Ty>,
    pub symbols: Vec<Symbol>,
    pub imported_types: BTreeMap<String, Symbol>,
    pub expressions: Vec<(Span, Ty)>,
}
impl Report {
    pub fn at(&self, pos: usize) -> Option<&Symbol> {
        self.symbols
            .iter()
            .filter(|s| s.span.start <= pos && pos <= s.span.end)
            .min_by_key(|s| (s.span.end == pos, s.span.len()))
    }
    pub(crate) fn emit(&mut self, span: Span, code: &'static str, msg: impl Into<String>) {
        self.issues.push(Diagnostic {
            span,
            code,
            message: msg.into(),
        })
    }
}
pub type Reports = BTreeMap<String, Report>;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub span: Span,
    pub goal: String,
    pub steps: Vec<rules::Step>,
}

/// Ordered by source path, then by the checker's stable obligation order.
pub type Certificates = BTreeMap<String, Vec<Evidence>>;

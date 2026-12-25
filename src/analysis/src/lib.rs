//! Semantic analysis shared by the command-line tools and language server.
mod check;
mod extension;
mod index;
pub mod ir;
mod obligation;
pub mod rules;
pub mod signature;

pub mod source;
pub use kataron_syntax as syntax;
pub use kataron_types as types;
use types::subtype;
pub mod workspace;

use std::collections::BTreeMap;
pub use syntax::{Document, Span};
use types::Ty;
pub use workspace::Workspace;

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
pub struct Fix {
    pub span: Span,
    pub title: String,
    pub replacement: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    pub fix: Option<Fix>,
    pub span: Span,
    pub code: &'static str,
    pub message: String,
}
#[derive(Default, Debug)]
pub struct Report {
    /// Function bodies successfully linked to Perl OP/PAD instructions.
    pub compiled: Vec<String>,
    pub(crate) conflicts: std::collections::BTreeSet<String>,
    pending: Vec<obligation::Obligation>,
    pub evidence: Vec<Evidence>,
    pub issues: Vec<Diagnostic>,
    // Storage bounds belong to declarations. The flow environment holds
    // only the current type of each visible binding.
    pub(crate) writes: BTreeMap<usize, Ty>,
    pub(crate) hash_writes: BTreeMap<usize, Ty>,
    pub(crate) storage: BTreeMap<usize, Ty>,
    pub symbols: Vec<Symbol>,
    pub(crate) constructors: BTreeMap<usize, Location>,
    pub(crate) blocked_imports: std::collections::BTreeSet<(usize, String)>,
    pub scopes: BTreeMap<usize, Span>,
    pub package_types: BTreeMap<String, BTreeMap<String, Symbol>>,
    pub imported_types: BTreeMap<String, Symbol>,
    pub expressions: Vec<(Span, Ty)>,
    /// Class used for dispatch at the occurrence, separate from storage.
    pub dispatch: BTreeMap<usize, String>,
    /// Unannotated result expressed in terms of a positional input.
    pub result_paths: BTreeMap<usize, String>,
    pub requirements: BTreeMap<usize, std::collections::BTreeSet<String>>,
    /// Tests on parameter storage, by declaration offset. These apply
    /// only on the matching path and never constrain all callers.
    pub guarded_uses: BTreeMap<usize, std::collections::BTreeSet<String>>,
}
impl Report {
    pub fn constructor_at(&self, start: usize) -> Option<&Location> {
        self.constructors.get(&start)
    }
    /// Declared storage is distinct from an expression's current flow type.
    pub fn storage_types(&self) -> &BTreeMap<usize, Ty> {
        &self.storage
    }
    pub fn write_type(&self, start: usize) -> Option<&Ty> {
        self.writes.get(&start)
    }

    pub fn visible(&self, s: &Symbol, at: usize) -> bool {
        self.scopes
            .get(&s.def.span.start)
            .is_none_or(|scope| scope.start <= at && at <= scope.end)
    }
    pub fn origin(&self, issue: &Diagnostic) -> Option<&Symbol> {
        // Index only enclosing expressions. A nested argument belongs to
        // the smallest call enclosing the entire failing site.
        let enclosing = self
            .expressions
            .iter()
            .filter(|(r, _)| r.start <= issue.span.start && r.end >= issue.span.end)
            .map(|(r, _)| (r.start, r.end))
            .collect::<BTreeMap<_, _>>();
        self.symbols
            .iter()
            .filter(|s| matches!(s.ty, Ty::Fn(_)) && !s.declaration)
            .filter_map(|s| {
                enclosing
                    .get(&s.span.start)
                    .map(|end| (end - s.span.start, s))
            })
            .min_by_key(|(len, _)| *len)
            .map(|(_, s)| s)
    }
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
            fix: None,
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

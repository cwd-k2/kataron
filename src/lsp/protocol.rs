//! Convert between canonical project paths, file URIs and UTF-16 LSP locations.
use kataron::{Document, Span};
use serde_json::{Value as Json, json};
use std::path::{Path, PathBuf};
use url::Url;
pub(super) fn file_path(uri: &str) -> Option<PathBuf> {
    Url::parse(uri).ok()?.to_file_path().ok()
}
pub(super) fn canonical(p: &Path) -> String {
    p.canonicalize()
        .as_deref()
        .unwrap_or(p)
        .to_string_lossy()
        .into_owned()
}
pub(super) fn path(uri: &str) -> Option<String> {
    file_path(uri).as_deref().map(canonical)
}
pub(super) fn uri(p: &str) -> String {
    Url::from_file_path(p).map(String::from).unwrap_or_default()
}
pub(super) fn position(doc: &Document, i: usize) -> Json {
    let (l, c) = doc.position(i);
    json!({"line":l,"character":c})
}
pub(super) fn range(doc: &Document, span: &Span) -> Json {
    json!({"start":position(doc,span.start),"end":position(doc,span.end)})
}
pub(super) fn offset(doc: &Document, p: &Json) -> Option<usize> {
    doc.offset(
        p["line"].as_u64()? as usize,
        p["character"].as_u64()? as usize,
    )
}

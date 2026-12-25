//! Project only the receiver expression and its known fields into LSP.
use super::*;
use kataron::{Report, types::Ty};

pub(super) fn complete(prefix: &str, report: &Report) -> Option<Vec<Json>> {
    let (before, partial) = prefix.rsplit_once('{')?;
    if !partial
        .trim_start()
        .chars()
        .all(|c| c.is_alphanumeric() || c == '_')
    {
        return None;
    }
    let before = before.trim_end();
    let object = before
        .strip_suffix("->")
        .or_else(|| before.ends_with(['}', ']']).then_some(before))?;
    let end = object.trim_end().len();
    let ty = report
        .expressions
        .iter()
        .filter(|(s, _)| s.end == end)
        .max_by_key(|(s, _)| s.len())
        .map(|(_, t)| t)
        .or_else(|| {
            report
                .symbols
                .iter()
                .find(|s| s.span.end == end)
                .map(|s| &s.ty)
        })?;
    let (Ty::Record(fields) | Ty::Open(fields, _)) = ty else {
        return None;
    };
    let owner = ty.notation();
    let items = fields.iter().map(|(name, (ty, optional))| {
        let detail = if *optional {
            ty.clone().nullable().notation()
        } else {
            ty.notation()
        };
        let mode = if *optional { "Optional" } else { "Required" };
        json!({"label": name, "kind": 5, "detail": detail,
               "documentation": format!("{mode} field of {owner}")})
    });
    Some(items.collect())
}

impl Server {
    pub(super) fn field_query(
        &self,
        file: &str,
        at: usize,
        method: &str,
        p: &Json,
    ) -> std::result::Result<Json, (i32, &'static str)> {
        if !matches!(
            method,
            "textDocument/rename" | "textDocument/references" | "textDocument/definition"
        ) {
            return Ok(Json::Null);
        }
        let Some(group) = self.ws.field_group(&self.analysis.reports, file, at) else {
            return Ok(Json::Null);
        };
        let renamed = p["newName"].as_str().unwrap_or_default();
        if method == "textDocument/rename" {
            if group.dynamic || !group.sites.iter().any(|s| s.declaration) {
                return Err((
                    -32602,
                    "field has no unique static ownership or uses dynamic keys",
                ));
            }
            if !renamed.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                || !renamed
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
                || group.siblings.contains(renamed)
            {
                return Err((-32602, "invalid or conflicting field name"));
            }
        }
        let mut edits: BTreeMap<String, Vec<Json>> = BTreeMap::new();
        let mut refs = vec![];
        for site in group.sites {
            let loc = site.location;
            let target = uri(&loc.file);
            let range = range(&self.ws.docs[&loc.file], &loc.span);
            match method {
                "textDocument/rename" => edits
                    .entry(target)
                    .or_default()
                    .push(json!({"range":range,"newText":renamed})),
                "textDocument/definition" if !site.declaration => {}
                "textDocument/references"
                    if site.declaration && p["context"]["includeDeclaration"] != true => {}
                _ => refs.push(json!({"uri":target,"range":range})),
            }
        }
        Ok(if method == "textDocument/rename" {
            json!({"changes":edits})
        } else {
            Json::Array(refs)
        })
    }
}

/// Explain the initializer with the exact subexpressions the checker saw.
/// Build the offset index once per request, not once per declaration.
pub(super) fn hints(doc: &Document, r: &Report, visible: Span) -> Json {
    let mut expressions = BTreeMap::new();
    for (span, t) in &r.expressions {
        if span.start >= visible.start && *t != Ty::Unknown {
            expressions
                .entry(span.start)
                .or_insert_with(Vec::new)
                .push((span, t));
        }
    }
    let mut items = vec![];
    for s in &r.symbols {
        if !s.declaration
            || s.span.end < visible.start
            || s.span.end > visible.end
            || matches!(s.ty, Ty::Unknown | Ty::Fn(_))
            || !s.name.starts_with(['$', '@', '%'])
        {
            continue;
        }
        let tail = doc.text[s.span.end..].trim_start();
        if tail.starts_with(':') {
            continue;
        }
        let mut hint = json!({"position":position(doc,s.span.end),"label":format!(": {}",s.notation()),"kind":1});
        if let Some(rhs) = tail.strip_prefix('=') {
            let start = doc.text.len() - rhs.trim_start().len();
            if let Some(values) = expressions.get(&start) {
                let mut steps = values
                    .iter()
                    .filter(|(span, _)| span.len() <= 120)
                    .take(6)
                    .map(|(span, t)| format!("{}: {}", &doc.text[(*span).clone()], t.notation()))
                    .collect::<Vec<_>>();
                steps.dedup();
                if !steps.is_empty() {
                    hint["tooltip"] = json!(steps.join("\n"));
                }
            }
        }
        items.push(hint);
    }
    Json::Array(items)
}

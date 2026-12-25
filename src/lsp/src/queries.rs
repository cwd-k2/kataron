use super::*;
use kataron::{Symbol, types::Ty};
fn kind(s: &Symbol) -> u8 {
    if matches!(s.ty, Ty::Fn(_)) { 12 } else { 13 }
}
impl Server {
    pub(super) fn query(
        &self,
        m: &str,
        p: &Json,
    ) -> std::result::Result<Json, (i32, &'static str)> {
        let Some(file) = p["textDocument"]["uri"].as_str().and_then(path) else {
            return Err((-32601, "unsupported request"));
        };
        let Some(doc) = self.analysis.workspace().docs.get(&file) else {
            return Ok(Json::Null);
        };
        let Some(r) = self.analysis.reports().get(&file) else {
            return Ok(Json::Null);
        };
        if m == "textDocument/codeAction" {
            if p["context"]["only"]
                .as_array()
                .is_some_and(|only| !only.iter().any(|v| v == "quickfix"))
            {
                return Ok(json!([]));
            }
            let (Some(start), Some(end)) = (
                offset(doc, &p["range"]["start"]),
                offset(doc, &p["range"]["end"]),
            ) else {
                return Ok(json!([]));
            };
            // Recompute from the current report, never trust client-supplied edits.
            let mut actions = vec![];
            for issue in r.issues() {
                if let Some(fix) = &issue.fix
                    && issue.span.end > start
                    && issue.span.start <= end
                {
                    let edit = json!({"range":range(doc,&fix.span),"newText":fix.replacement});
                    actions.push(json!({"title":fix.title, "kind":"quickfix",
                        "edit":{"changes":{(uri(&file)):[edit]}}}));
                }
            }
            return Ok(Json::Array(actions));
        }
        if m == "textDocument/formatting" {
            let formatted = doc.formatted();
            return Ok(if formatted == doc.text {
                json!([])
            } else {
                json!([{"range":range(doc,&(0..doc.text.len())),"newText":formatted}])
            });
        }
        if m == "textDocument/semanticTokens/full" {
            return Ok(tokens::encode(doc, r, 0..doc.text.len()));
        }
        if m == "textDocument/semanticTokens/range" {
            let start = offset(doc, &p["range"]["start"]).ok_or((-32602, "invalid range start"))?;
            let end = offset(doc, &p["range"]["end"]).ok_or((-32602, "invalid range end"))?;
            return Ok(tokens::encode(doc, r, start..end));
        }
        let display = Symbol::notation;
        let decls = || r.symbols().iter().filter(|s| s.declaration);
        if m == "textDocument/documentSymbol" {
            return Ok(Json::Array(decls().map(|s|json!({"name":s.name,"detail":display(s),"kind":kind(s),"range":range(doc,&s.span),"selectionRange":range(doc,&s.span)})).collect()));
        }
        if m == "textDocument/inlayHint" {
            let start = offset(doc, &p["range"]["start"]).unwrap_or(0);
            let end = offset(doc, &p["range"]["end"]).unwrap_or(doc.text.len());
            let hints = kataron_editor::hints(doc,r,start..end).into_iter().map(|hint|{
                let mut item=json!({"position":position(doc,hint.offset),"label":format!(": {}",hint.ty),"kind":1});
                if let Some(text)=hint.explanation {item["tooltip"]=json!(text);}
                item
            });
            return Ok(Json::Array(hints.collect()));
        }
        let Some(at) = offset(doc, &p["position"]) else {
            return Ok(Json::Null);
        };
        if m == "textDocument/completion" {
            use kataron_editor::Category;
            let items = kataron_editor::complete(doc, r, &file, at)
                .into_iter()
                .map(|c| {
                    let kind = match c.category {
                        Category::Function => 3,
                        Category::Field => 5,
                        Category::Variable => 6,
                        Category::Type => 7,
                    };
                    let mut item = json!({"label":c.label,"kind":kind});
                    if let Some(detail) = c.detail {
                        item["detail"] = json!(detail);
                    }
                    if let Some(text) = c.documentation {
                        item["documentation"] = json!(text);
                    }
                    item
                });
            return Ok(Json::Array(items.collect()));
        }
        if m == "textDocument/signatureHelp" {
            if let Some((name, sig, active)) = kataron_editor::signature(&doc.text[..at], r) {
                let args: Vec<_> = sig
                    .args
                    .iter()
                    .map(|a| json!({"label":a.notation()}))
                    .collect();
                return Ok(
                    json!({"signatures":[{"label":format!("{name}: {}",sig.notation()),"parameters":args}],"activeSignature":0,"activeParameter":active}),
                );
            }
            return Ok(Json::Null);
        }
        if m == "textDocument/hover" {
            return Ok(
                kataron_editor::hover(r, at).map_or(Json::Null, |(span, value)| {
                    json!({
                        "contents":{"kind":"plaintext","value":value},"range":range(doc,span)
                    })
                }),
            );
        }
        self.navigation(&file, at, m, p)
    }
}

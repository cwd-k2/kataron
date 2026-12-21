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
        let Some(doc) = self.ws.docs.get(&file) else {
            return Ok(Json::Null);
        };
        let Some(r) = self.analysis.reports.get(&file) else {
            return Ok(Json::Null);
        };
        let decls = || r.symbols.iter().filter(|s| s.declaration);
        if m == "textDocument/documentSymbol" {
            return Ok(Json::Array(decls().map(|s|json!({"name":s.name,"detail":s.ty.to_string(),"kind":kind(s),"range":range(doc,&s.span),"selectionRange":range(doc,&s.span)})).collect()));
        }
        if m == "textDocument/inlayHint" {
            let start = offset(doc, &p["range"]["start"]).unwrap_or(0);
            let end = offset(doc, &p["range"]["end"]).unwrap_or(doc.text.len());
            return Ok(Json::Array(decls().filter(|s|s.span.end>=start&&s.span.end<=end&&s.ty!=Ty::Unknown&&!matches!(s.ty,Ty::Fn(_))&&!doc.text[s.span.end..].trim_start().starts_with(":T(")).map(|s|json!({"position":position(doc,s.span.end),"label":format!(": {}",s.ty),"kind":1})).collect()));
        }
        let Some(at) = offset(doc, &p["position"]) else {
            return Ok(Json::Null);
        };
        if m == "textDocument/completion" {
            let mut items = BTreeMap::new();
            for s in decls().filter(|s| s.span.start <= at || kind(s) == 12) {
                items.insert(&s.name,json!({"label":s.name,"detail":s.ty.to_string(),"kind":if kind(s)==12{3}else{6}}));
            }
            return Ok(Json::Array(items.into_values().collect()));
        }
        if m == "textDocument/signatureHelp" {
            let Some((pre, post)) = doc.text[..at].rsplit_once('(') else {
                return Ok(Json::Null);
            };
            let name = pre
                .trim_end()
                .rsplit(|c: char| !c.is_alphanumeric() && c != '_' && c != ':')
                .next()
                .unwrap_or("");
            // Different calls to one function may select different signatures.
            let current = pre.trim_end().len();
            let symbol = r
                .symbols
                .iter()
                .find(|s| s.name == name && s.span.end == current)
                .or_else(|| decls().find(|s| s.name == name));
            if let Some(s) = symbol {
                if let Ty::Fn(sig) = &s.ty {
                    let args: Vec<_> = sig
                        .args
                        .iter()
                        .map(|a| json!({"label":a.to_string()}))
                        .collect();
                    return Ok(
                        json!({"signatures":[{"label":format!("{name}({sig})"),"parameters":args}],"activeSignature":0,"activeParameter":post.matches(',').count()}),
                    );
                }
            }
            return Ok(Json::Null);
        }
        if m == "textDocument/hover" {
            let symbol = r.at(at);
            let mut lines = vec![];
            if let Some(s) = symbol {
                lines.push(format!("{}: {}", s.name, s.ty));
            }
            // For nested calls use only the innermost obligation at the cursor.
            let proof = r
                .evidence
                .iter()
                .filter(|e| e.span.contains(&at))
                .min_by_key(|e| e.span.len());
            if let Some(first) = proof {
                for e in r.evidence.iter().filter(|e| e.span == first.span) {
                    let reason = e
                        .steps
                        .last()
                        .and_then(|s| s.rule.as_deref())
                        .unwrap_or("assumption");
                    lines.push(format!("{}  [{}]", e.goal, reason));
                }
            }
            if lines.is_empty() {
                return Ok(Json::Null);
            }
            let span = symbol
                .map(|s| &s.span)
                .or_else(|| proof.map(|e| &e.span))
                .unwrap();
            return Ok(
                json!({"contents":{"kind":"plaintext","value":lines.join("\n")},"range":range(doc,span)}),
            );
        }
        let Some(s) = r.at(at) else {
            return Ok(Json::Null);
        };
        // A rule can supply a signature even when no source definition exists.
        if !s.declaration && s.def.file == file && s.def.span == s.span {
            return Ok(Json::Null);
        }
        let uses = || {
            self.analysis.reports.iter().flat_map(|(f, r)| {
                r.symbols
                    .iter()
                    .filter(|other| other.def == s.def)
                    .map(move |v| (f, v))
            })
        };
        Ok(match m{
            "textDocument/definition"=>json!({"uri":uri(&s.def.file),"range":range(&self.ws.docs[&s.def.file],&s.def.span)}),
            "textDocument/references"=>Json::Array(uses().filter(|(_,u)|!u.declaration||p["context"]["includeDeclaration"]==true).map(|(file,u)|json!({"uri":uri(file),"range":range(&self.ws.docs[file],&u.span)})).collect()),
            "textDocument/rename"=>{
                let new=p["newName"].as_str().unwrap_or("").trim_start_matches(['$','@','%']);
                if !new.starts_with(|c:char|c.is_ascii_alphabetic()||c=='_')||!new.chars().all(|c|c.is_ascii_alphanumeric()||c=='_'){return Err((-32602,"expected an identifier"))}
                let mut changes:BTreeMap<String,Vec<Json>>=BTreeMap::new();
                for (file,u) in uses(){
                    let prefix=if let Some(i)=u.name.rfind("::"){&u.name[..i+2]}else if u.name.starts_with(['$','@','%','&']){&u.name[..1]}else{""};
                    let replacement=format!("{prefix}{new}");
                    if self.analysis.reports[file].symbols.iter().any(|x|x.declaration&&x.name==replacement&&x.def!=s.def){return Err((-32602,"name already declared"))}
                    changes.entry(uri(file)).or_default().push(json!({"range":range(&self.ws.docs[file],&u.span),"newText":replacement}));
                }
                json!({"changes":changes})
            }
            _=>return Err((-32601,"unsupported request"))
        })
    }
}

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
            for issue in &r.issues {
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
            let mut data = vec![];
            let mut prev = (0, 0);
            for (span, kind) in doc.contract_tokens() {
                let (line, col) = doc.position(span.start);
                let kind = if r.at(span.start).is_some_and(|s| matches!(s.ty, Ty::Var(_))) {
                    2
                } else {
                    kind
                };
                data.extend([
                    line - prev.0,
                    if prev.0 == line { col - prev.1 } else { col },
                    span.len(),
                    kind as usize,
                    0,
                ]);
                prev = (line, col);
            }
            return Ok(json!({"data":data}));
        }
        let display = Symbol::notation;
        let decls = || r.symbols.iter().filter(|s| s.declaration);
        if m == "textDocument/documentSymbol" {
            return Ok(Json::Array(decls().map(|s|json!({"name":s.name,"detail":display(s),"kind":kind(s),"range":range(doc,&s.span),"selectionRange":range(doc,&s.span)})).collect()));
        }
        if m == "textDocument/inlayHint" {
            let start = offset(doc, &p["range"]["start"]).unwrap_or(0);
            let end = offset(doc, &p["range"]["end"]).unwrap_or(doc.text.len());
            return Ok(Json::Array(decls().filter(|s|s.span.end>=start&&s.span.end<=end&&s.ty!=Ty::Unknown&&!matches!(s.ty,Ty::Fn(_))&&s.name.starts_with(['$','@','%'])&&!doc.text[s.span.end..].trim_start().starts_with(':')).map(|s|json!({"position":position(doc,s.span.end),"label":format!(": {}",display(s)),"kind":1})).collect()));
        }
        let Some(at) = offset(doc, &p["position"]) else {
            return Ok(Json::Null);
        };
        if m == "textDocument/completion" {
            let mut items = BTreeMap::new();
            let package = doc.package_at(at);
            for s in r
                .package_types
                .get(package)
                .into_iter()
                .flat_map(|p| p.values())
            {
                items.insert(
                    &s.name,
                    json!({"label":s.name,"detail":display(s),"kind":7}),
                );
            }
            for s in decls().filter(|s| {
                (s.span.start <= at || kind(s) == 12)
                    && r.visible(s, at)
                    && (s.name.starts_with(['$', '@', '%'])
                        || doc.package_at(s.span.start) == package)
            }) {
                items.insert(
                    &s.name,
                    json!({"label":s.name,"detail":display(s),"kind":if kind(s)==12{3}else{6}}),
                );
            }
            for s in r.symbols.iter().filter(|s| {
                !s.declaration
                    && s.def.file != file
                    && kind(s) == 12
                    && doc.package_at(s.span.start) == package
            }) {
                items
                    .entry(&s.name)
                    .or_insert_with(|| json!({"label":s.name,"detail":display(s),"kind":3}));
            }
            let mut items = items.into_values().collect::<Vec<_>>();
            let prefix = doc.text[..at].trim_end();
            if prefix.ends_with([':', '<', '|'])
                || prefix
                    .rsplit_once(':')
                    .is_some_and(|(_, v)| v.trim().chars().all(char::is_alphabetic))
            {
                for t in [
                    "Int",
                    "Num",
                    "Str",
                    "Bool",
                    "Undef",
                    "Any",
                    "Void",
                    "Never",
                    "Tuple",
                    "TupleRef",
                    "Array",
                    "ArrayRef",
                    "Hash",
                    "HashRef",
                    "ScalarRef",
                    "Type",
                    "Effect",
                    "Pure",
                    "AnyEffect",
                    "Kind",
                    "Row",
                    "Prop",
                ] {
                    items.push(json!({"label":t,"kind":7}));
                }
            }
            if let Some((object, _)) = prefix
                .rsplit_once("->{")
                .filter(|(_, partial)| partial.chars().all(|c| c.is_alphanumeric() || c == '_'))
            {
                let end = object.trim_end().len();
                if let Some(s) = r.symbols.iter().find(|s| s.span.end == end) {
                    if let Ty::Record(fields) | Ty::Open(fields, _) = &s.ty {
                        items=fields.iter().map(|(k,(t,opt))|json!({"label":k,"kind":5,"detail":if *opt{t.clone().nullable().notation()}else{t.notation()}})).collect()
                    }
                }
            }
            return Ok(Json::Array(items));
        }
        if m == "textDocument/signatureHelp" {
            let Some((pre, active)) = call_site(&doc.text[..at]) else {
                return Ok(Json::Null);
            };
            let name = pre
                .trim_end()
                .trim_end_matches("->")
                .trim_end()
                .rsplit(|c: char| !c.is_alphanumeric() && c != '_' && c != ':' && c != '$')
                .next()
                .unwrap_or("");
            // Different calls to one function may select different signatures.
            let current = pre.trim_end().trim_end_matches("->").trim_end().len();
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
                        .map(|a| json!({"label":a.notation()}))
                        .collect();
                    return Ok(
                        json!({"signatures":[{"label":format!("{name}: {}",sig.notation()),"parameters":args}],"activeSignature":0,"activeParameter":active}),
                    );
                }
            }
            return Ok(Json::Null);
        }
        if m == "textDocument/hover" {
            let symbol = r.at(at);
            let mut lines = vec![];
            if let Some(s) = symbol {
                lines.push(format!("{}: {}", s.name, display(s)));
                if s.declaration {
                    if let Some(uses) = r.guarded_uses.get(&s.span.start) {
                        lines.push(format!(
                            "guarded uses: {}",
                            uses.iter().cloned().collect::<Vec<_>>().join(", ")
                        ));
                    }
                }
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
            let failure = r.issues.iter().find(|d| d.span.contains(&at));
            if let Some(d) = failure {
                lines.push(format!("{}: {}", d.code, d.message));
                if let Some(source) = r.origin(d) {
                    lines.push(format!("{} requires {}", source.name, source.notation()))
                }
            }
            if lines.is_empty() {
                if let Some((site, t)) = r
                    .expressions
                    .iter()
                    .filter(|(s, t)| s.contains(&at) && *t != Ty::Unknown)
                    .min_by_key(|(s, _)| s.len())
                {
                    return Ok(
                        json!({"contents":{"kind":"plaintext","value":t.notation()},"range":range(doc,site)}),
                    );
                }
                return Ok(Json::Null);
            }
            let span = symbol
                .map(|s| &s.span)
                .or_else(|| proof.map(|e| &e.span))
                .or_else(|| failure.map(|d| &d.span))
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
                    let report=&self.analysis.reports[file];
                    let doc=&self.ws.docs[file];
                    let pkg=doc.package_at(u.span.start);
                    let conflict=report.symbols.iter().any(|x|x.declaration&&x.name==replacement&&x.def!=s.def
                        && (report.visible(x,u.span.start)||u.declaration&&report.visible(u,x.span.start))
                        && (x.name.starts_with(['$','@','%']) || doc.package_at(x.span.start)==pkg));
                    let imported=report.package_types.get(pkg).and_then(|names|names.get(&replacement)).is_some_and(|x|x.def!=s.def);
                    if conflict || imported{return Err((-32602,"name already declared"))}
                    changes.entry(uri(file)).or_default().push(json!({"range":range(&self.ws.docs[file],&u.span),"newText":replacement}));
                }
                json!({"changes":changes})
            }
            _=>return Err((-32601,"unsupported request"))
        })
    }
}

// Keep commas in nested calls, strings and literal containers local to
// their own frame. Works while the user is still typing a closing delimiter.
fn call_site(text: &str) -> Option<(&str, usize)> {
    let mut stack = vec![];
    let mut quote = None;
    let mut escaped = false;
    let mut comment = false;
    for (i, c) in text.char_indices() {
        if comment {
            comment = c != '\n';
            continue;
        }
        if let Some(q) = quote {
            if escaped {
                escaped = false
            } else if c == '\\' {
                escaped = true
            } else if c == q {
                quote = None
            }
            continue;
        }
        match c {
            '#' => comment = true,
            '\'' | '"' => quote = Some(c),
            '(' | '{' | '[' => stack.push((i, c, 0)),
            ')' | '}' | ']' => {
                stack.pop();
            }
            ',' => {
                if let Some((_, _, n)) = stack.last_mut() {
                    *n += 1
                }
            }
            _ => {}
        }
    }
    stack
        .into_iter()
        .rev()
        .find(|(_, c, _)| *c == '(')
        .map(|(i, _, n)| (&text[..i], n))
}

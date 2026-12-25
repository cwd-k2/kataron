mod queries;
use kataron::{
    Document, Span, Workspace,
    rules::{MANIFEST, Rules},
    workspace::Snapshot,
};
use lsp_server::{Connection, Message, Notification, Response};
use serde_json::{Value as Json, json};
use std::{collections::BTreeMap, error::Error};
use url::Url;
type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;
#[derive(Default)]
struct Server {
    ws: Workspace,
    manifest: Option<std::path::PathBuf>,
    analysis: Snapshot,
    open: BTreeMap<String, i64>,
}
fn path(uri: &str) -> Option<String> {
    let p = Url::parse(uri).ok()?.to_file_path().ok()?;
    Some(p.canonicalize().unwrap_or(p).to_string_lossy().into())
}
fn uri(p: &str) -> String {
    Url::from_file_path(p).map(String::from).unwrap_or_default()
}
fn position(doc: &Document, i: usize) -> Json {
    let (l, c) = doc.position(i);
    json!({"line":l,"character":c})
}
fn range(doc: &Document, span: &Span) -> Json {
    json!({"start":position(doc,span.start),"end":position(doc,span.end)})
}
fn offset(doc: &Document, p: &Json) -> Option<usize> {
    doc.offset(
        p["line"].as_u64()? as usize,
        p["character"].as_u64()? as usize,
    )
}
impl Server {
    fn load_sources(&mut self) {
        let Some(root) = self.manifest.as_deref().and_then(std::path::Path::parent) else {
            return;
        };
        let mut fresh = Workspace::default();
        if let Err(e) = fresh.load(root) {
            eprintln!("kataron-lsp: {e}");
            return;
        }
        for file in self.open.keys() {
            if let Some(doc) = self.ws.docs.remove(file) {
                fresh.docs.insert(file.clone(), doc);
            }
        }
        self.ws.docs = fresh.docs;
    }
    fn reload(&mut self, c: &Connection) -> Result<()> {
        let Some(file) = &self.manifest else {
            return Ok(());
        };
        let loaded = match file.try_exists() {
            Ok(true) => Rules::load(file),
            Ok(false) => Ok(Rules::default()),
            Err(e) => Err(e.to_string()),
        };
        let mut diagnostics = Vec::new();
        let rules = loaded.unwrap_or_else(|message| {
            let pos = json!({"line":0,"character":0});
            diagnostics.push(
                json!({"source":"kataron","code":"InvalidRules","severity":1,"message":message,
                "range":{"start":pos,"end":pos}}),
            );
            Rules::default()
        });
        c.sender.send(
            Notification::new(
                "textDocument/publishDiagnostics".into(),
                json!({
                    "uri":uri(&file.to_string_lossy()),"diagnostics":diagnostics
                }),
            )
            .into(),
        )?;
        self.ws.set_rules(rules);
        self.analysis = self.ws.snapshot();
        self.publish_open(c, None)
    }

    fn update(&mut self, method: &str, p: &Json) -> Option<String> {
        let td = &p["textDocument"];
        let file = path(td["uri"].as_str()?)?;
        match method {
            "textDocument/didOpen" => {
                self.ws.insert(&file, td["text"].as_str()?.into());
            }
            "textDocument/didChange" => {
                let v = td["version"].as_i64()?;
                if self.open.get(&file).is_some_and(|old| *old >= v) {
                    return None;
                }
                let mut draft = self.ws.docs.get(&file)?.clone();
                let doc = &mut draft;
                for change in p["contentChanges"].as_array()? {
                    let text = change["text"].as_str()?;
                    if let Some(r) = change.get("range") {
                        let start = offset(doc, &r["start"])?;
                        let end = offset(doc, &r["end"])?;
                        if start > end {
                            return None;
                        }
                        doc.replace(start..end, text);
                    } else {
                        *doc = Document::new(text.into())
                    }
                }
                self.ws.docs.insert(file.clone(), draft);
            }
            "textDocument/didClose" => {
                self.open.remove(&file);
                if let Ok(doc) = Document::read(std::path::Path::new(&file)) {
                    self.ws.docs.insert(file.clone(), doc);
                } else {
                    self.ws.docs.remove(&file);
                }
                return Some(file);
            }
            "textDocument/didSave" => return Some(file),
            _ => return None,
        }
        self.open
            .insert(file.clone(), td["version"].as_i64().unwrap_or(0));
        Some(file)
    }
    fn publish(&mut self, c: &Connection, changed: &str) -> Result<()> {
        let local = self.analysis.update(&self.ws, changed);
        if !self.open.contains_key(changed) {
            c.sender.send(
                Notification::new(
                    "textDocument/publishDiagnostics".into(),
                    json!({"uri":uri(changed),"diagnostics":[]}),
                )
                .into(),
            )?;
        }
        self.publish_open(c, local.then_some(changed))
    }

    fn publish_open(&self, c: &Connection, only: Option<&str>) -> Result<()> {
        for (file, version) in &self.open {
            if only.is_some_and(|name| name != file) {
                continue;
            }
            let doc = &self.ws.docs[file];
            let report = &self.analysis.reports[file];
            let issues=report.issues.iter().map(|d|{
                let mut diagnostic=json!({"source":"kataron","code":d.code,"message":d.message,"severity":if d.code=="Unchecked"{4}else{1},"range":range(doc,&d.span)});
                if let Some(origin)=report.origin(d){
                    if let Some(source)=self.ws.docs.get(&origin.def.file){
                        diagnostic["relatedInformation"]=json!([{"location":{"uri":uri(&origin.def.file),"range":range(source,&origin.def.span)},"message":format!("{}: {}",origin.name,origin.notation())}]);
                    }
                }
                diagnostic
            }).collect::<Vec<_>>();
            c.sender.send(
                Notification::new(
                    "textDocument/publishDiagnostics".into(),
                    json!({"uri":uri(file),"version":version,"diagnostics":issues}),
                )
                .into(),
            )?;
        }
        Ok(())
    }
}
fn main() -> Result<()> {
    let (c, threads) = Connection::stdio();
    let init=c.initialize(json!({
        "documentFormattingProvider":true,
        "codeActionProvider":{"codeActionKinds":["quickfix"]},
        "semanticTokensProvider":{"legend":{"tokenTypes":["keyword","type","typeParameter"],"tokenModifiers":[]},"full":true},
        "positionEncoding":"utf-16","textDocumentSync":{"openClose":true,"change":2,"save":true},
        "hoverProvider":true,"definitionProvider":true,"referencesProvider":true,
        "documentSymbolProvider":true,"completionProvider":{"triggerCharacters":[":","{","<","|"]},"renameProvider":true,"inlayHintProvider":true,"signatureHelpProvider":{"triggerCharacters":["(",","]}
    }))?;
    let mut server = Server::default();
    if let Some(root) = init["rootUri"]
        .as_str()
        .or_else(|| init["workspaceFolders"][0]["uri"].as_str())
        .and_then(path)
    {
        server.manifest = Some(std::path::Path::new(&root).join(MANIFEST));
        server.load_sources();
    }
    server.reload(&c)?;
    for msg in &c.receiver {
        match msg {
            Message::Request(r) => {
                if c.handle_shutdown(&r)? {
                    break;
                }
                let response = match server.query(&r.method, &r.params) {
                    Ok(result) => Response::new_ok(r.id, result),
                    Err((code, message)) => Response::new_err(r.id, code, message.to_owned()),
                };
                c.sender.send(response.into())?;
            }
            Message::Notification(n) => {
                if n.method == "workspace/didChangeWatchedFiles" {
                    // Only rescan the configured project. Never load an arbitrary
                    // path supplied in a notification or overwrite open buffers.
                    let sources = n.params["changes"].as_array().is_some_and(|xs| {
                        xs.iter().any(|v| {
                            v["uri"].as_str().and_then(path).is_some_and(|file| {
                                let p = std::path::Path::new(&file);
                                matches!(
                                    p.extension().and_then(|x| x.to_str()),
                                    Some("pl" | "pm" | "t")
                                ) && server
                                    .manifest
                                    .as_deref()
                                    .and_then(std::path::Path::parent)
                                    .is_some_and(|root| p.starts_with(root))
                            })
                        })
                    });
                    if sources {
                        server.load_sources()
                    }
                    if n.params["changes"].as_array().is_some_and(|changes| {
                        changes.iter().any(|change| {
                            change["uri"]
                                .as_str()
                                .and_then(|s| Url::parse(s).ok()?.to_file_path().ok())
                                .is_some_and(|p| server.manifest.as_ref() == Some(&p))
                        })
                    }) {
                        server.reload(&c)?;
                    } else if sources {
                        server.analysis = server.ws.snapshot();
                        server.publish_open(&c, None)?;
                    }
                } else if let Some(file) = server.update(&n.method, &n.params) {
                    server.publish(&c, &file)?
                }
            }
            _ => {}
        }
    }
    drop(c);
    threads.join()?;
    Ok(())
}

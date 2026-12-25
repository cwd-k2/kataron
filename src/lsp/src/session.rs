//! Own project discovery, editor overlays, invalidation and publication.
use super::*;
use kataron::rules::Rules;
use kataron_project::rules::MANIFEST;
use kataron_project::{interface_package, provider_imports};
use lsp_server::Notification;
use std::path::Path;
impl Server {
    pub(super) fn initialize(c: &Connection, init: &Json) -> Result<Self> {
        let mut server = Server {
            inc: PerlPath::discover(&[]),
            ..Server::default()
        };
        if let Some(root) = init["rootUri"]
            .as_str()
            .or_else(|| init["workspaceFolders"][0]["uri"].as_str())
            .and_then(path)
        {
            server.manifest = Some(Path::new(&root).join(MANIFEST));
            server.load_sources();
        }
        server.reload(c)?;
        Ok(server)
    }

    pub(super) fn notify(&mut self, c: &Connection, n: Notification) -> Result<()> {
        if n.method == "workspace/didChangeWatchedFiles" {
            self.watched(c, &n.params)
        } else if let Some((file, discover)) = self.update(&n.method, &n.params) {
            self.publish(c, &file, discover)
        } else {
            Ok(())
        }
    }

    fn watched(&mut self, c: &Connection, params: &Json) -> Result<()> {
        let Some(manifest) = self.manifest.as_deref() else {
            self.refresh_interfaces();
            return self.publish_open(c, None);
        };
        // Rescan only known roots. Notifications cannot directly load arbitrary
        // paths or replace an open buffer with its on-disk counterpart.
        let root = manifest.parent();
        let mut sources = false;
        let mut rules = false;
        for change in params["changes"].as_array().into_iter().flatten() {
            let Some(path) = change["uri"].as_str().and_then(protocol::file_path) else {
                continue;
            };
            rules |= path == manifest;
            if !sources {
                let file = protocol::canonical(&path);
                let p = Path::new(&file);
                sources = self.installed.contains(&file)
                    || kataron::source::is_source(p) && root.is_some_and(|dir| p.starts_with(dir));
            }
            if sources && rules {
                break;
            }
        }
        if sources {
            self.load_sources();
        }
        if rules {
            self.reload(c)?;
        } else if sources {
            self.analysis = self.ws.snapshot();
            self.publish_open(c, None)?;
        }
        Ok(())
    }

    fn load_sources(&mut self) {
        let Some(root) = self.manifest.as_deref().and_then(Path::parent) else {
            return;
        };
        let mut fresh = Workspace::default();
        if let Err(e) = kataron_project::load(&mut fresh, root) {
            eprintln!("kataron lsp: {e}");
            return;
        }
        for file in self.open.keys() {
            if let Some(doc) = self.ws.docs.remove(file) {
                fresh.docs.insert(file.clone(), doc);
            }
        }
        self.ws.docs = fresh.docs;
        self.installed.retain(|path| self.open.contains_key(path));
        self.resolve_installed();
    }
    fn reload(&mut self, c: &Connection) -> Result<()> {
        let Some(file) = &self.manifest else {
            return Ok(());
        };
        let loaded = match file.try_exists() {
            Ok(true) => kataron_project::rules::load(&[file]),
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

    fn update(&mut self, method: &str, p: &Json) -> Option<(String, bool)> {
        let td = &p["textDocument"];
        let file = path(td["uri"].as_str()?)?;
        let mut discover = self.manifest.is_none();
        match method {
            "textDocument/didOpen" => {
                let doc = Document::new(td["text"].as_str()?.into());
                discover |= kataron::source::is_interface(&file)
                    || self.ws.docs.get(&file).map_or_else(
                        || provider_imports(&doc).next().is_some(),
                        |old| !provider_imports(old).eq(provider_imports(&doc)),
                    );
                self.ws.docs.insert(file.clone(), doc);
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
                // Ordinary body edits do not change the lookup paths.
                let old = &self.ws.docs[&file];
                discover = !provider_imports(old).eq(provider_imports(&draft))
                    || kataron::source::is_interface(&file)
                        && interface_package(old) != interface_package(&draft);
                self.ws.docs.insert(file.clone(), draft);
            }
            "textDocument/didClose" => {
                self.open.remove(&file);
                discover |= kataron::source::is_interface(&file)
                    || self
                        .ws
                        .docs
                        .get(&file)
                        .is_some_and(|d| provider_imports(d).next().is_some());
                if let Ok(doc) = kataron_project::read_document(Path::new(&file)) {
                    discover |= provider_imports(&doc).next().is_some();
                    self.ws.docs.insert(file.clone(), doc);
                } else {
                    self.ws.docs.remove(&file);
                }
                return Some((file, discover));
            }
            "textDocument/didSave" => return Some((file, discover)),
            _ => return None,
        }
        self.open
            .insert(file.clone(), td["version"].as_i64().unwrap_or(0));
        Some((file, discover))
    }
    // Keep unsaved files authoritative. Only paths selected by imports
    // may enter the workspace from outside the project.
    fn resolve_installed(&mut self) {
        self.installed.retain(|file| {
            if self.open.contains_key(file) {
                true
            } else {
                self.ws.docs.remove(file);
                false
            }
        });
        let base = self
            .manifest
            .as_deref()
            .and_then(Path::parent)
            .unwrap_or(Path::new("."));
        match kataron_project::load_installed(&mut self.ws, &self.inc, base) {
            Ok(files) => self.installed.extend(files),
            Err(e) => eprintln!("kataron lsp: {e}"),
        }
    }

    fn refresh_interfaces(&mut self) {
        if self.manifest.is_none() {
            self.ws.docs.retain(|file, _| self.open.contains_key(file));
            for file in self.open.keys() {
                if let Err(e) = kataron_project::load_interfaces(&mut self.ws, file) {
                    eprintln!("kataron lsp: {e}");
                }
            }
        }
        self.resolve_installed();
        self.analysis = self.ws.snapshot();
    }
    fn publish(&mut self, c: &Connection, changed: &str, discover: bool) -> Result<()> {
        let local = if discover {
            self.refresh_interfaces();
            false
        } else {
            self.analysis.update(&self.ws, changed)
        };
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
                if let Some(origin)=report.origin(d)
                    && let Some(source)=self.ws.docs.get(&origin.def.file){
                        diagnostic["relatedInformation"]=json!([{"location":{"uri":uri(&origin.def.file),"range":range(source,&origin.def.span)},"message":format!("{}: {}",origin.name,origin.notation())}]);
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

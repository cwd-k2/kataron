//! Own project discovery, editor overlays, invalidation and publication.
use super::*;
use kataron::rules::Rules;
use kataron_project::rules::MANIFEST;
mod buffers;
mod diagnostics;
mod sources;
mod watches;
use lsp_server::Notification;
use std::path::Path;
pub(super) use watches::Watches;
impl Server {
    pub(super) fn initialize(c: &Connection, init: &Json) -> Result<Self> {
        let mut server = Server {
            inc: PerlPath::discover(&[]),
            watches: Watches::new(&init["capabilities"]),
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
        let mut providers = false;
        let mut rules = false;
        for change in params["changes"].as_array().into_iter().flatten() {
            let Some(path) = change["uri"].as_str().and_then(protocol::file_path) else {
                continue;
            };
            rules |= path == manifest;
            if !sources {
                let file = protocol::canonical(&path);
                let p = Path::new(&file);
                sources =
                    kataron::source::is_source(p) && root.is_some_and(|dir| p.starts_with(dir));
                providers |= !sources && self.installed.affected(&path);
            }
            if sources && rules {
                break;
            }
        }
        if sources {
            self.load_sources();
        } else if providers {
            self.resolve_installed();
        }
        if rules {
            self.reload(c)?;
        } else if sources || providers {
            self.analysis = self.ws.snapshot();
            self.publish_open(c, None)?;
        }
        Ok(())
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
        let rules = diagnostics::manifest(c, file, loaded)?;
        self.ws.set_rules(rules);
        self.analysis.update(&self.ws, &file.to_string_lossy());
        self.publish_open(c, None)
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
            diagnostics::publish(c, &uri(changed), None, vec![])?;
        }
        self.publish_open(c, local.then_some(changed))
    }
}

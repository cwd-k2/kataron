//! Coordinate project discovery, snapshot updates and client publication.
mod buffers;
mod diagnostics;
mod sources;
mod watches;

use super::*;
pub(super) use diagnostics::InterfaceStatus;
use kataron::rules::Rules;
use kataron_project::rules::{MANIFEST, MODULE};
use lsp_server::Notification;
use sources::Refresh;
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

    pub(super) fn sync_client(&mut self, c: &Connection) -> Result<()> {
        let root = self.manifest.as_deref().and_then(Path::parent);
        self.interface_status.publish(c, root)?;
        self.sync_watches(c)
    }

    pub(super) fn notify(&mut self, c: &Connection, n: Notification) -> Result<()> {
        if n.method == "workspace/didChangeWatchedFiles" {
            self.watched(c, &n.params)
        } else {
            let Some(file) = n.params["textDocument"]["uri"].as_str().and_then(path) else {
                return Ok(());
            };
            let Some(edit) = buffers::decode(&n.method, &n.params, self.open.get(&file)) else {
                return Ok(());
            };
            let refresh = self.apply(&file, edit);
            if self
                .manifest
                .as_ref()
                .is_some_and(|p| p.is_file() && p.with_file_name(MODULE) == Path::new(&file))
            {
                return self.reload(c);
            }
            self.publish(c, &file, refresh)
        }
    }

    fn watched(&mut self, c: &Connection, params: &Json) -> Result<()> {
        let Some(manifest) = self.manifest.as_deref() else {
            self.refresh_interfaces();
            self.analysis.refresh(&self.ws);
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
            rules |= path == manifest || path == manifest.with_file_name(MODULE);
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
            self.analysis.refresh(&self.ws);
            self.publish_open(c, None)?;
        }
        Ok(())
    }

    fn reload(&mut self, c: &Connection) -> Result<()> {
        let Some(file) = &self.manifest else {
            return Ok(());
        };
        // A .pt module is already in the source snapshot, including unsaved
        // edits. Never merge a stale cache into that same theory.
        let source = file.with_file_name(MODULE);
        let loaded = if self.ws.docs.contains_key(&protocol::canonical(&source)) {
            Ok(Rules::default())
        } else {
            match file.try_exists() {
                Ok(true) => kataron_project::rules::load(&[file]),
                Ok(false) => Ok(Rules::default()),
                Err(e) => Err(e.to_string()),
            }
        };
        diagnostics::manifest(c, file, loaded.as_ref().err().map(String::as_str))?;
        self.ws.set_rules(loaded.unwrap_or_default());
        self.analysis.update(&self.ws, &file.to_string_lossy());
        self.publish_open(c, None)
    }

    fn publish(&mut self, c: &Connection, changed: &str, refresh: Refresh) -> Result<()> {
        let local = if refresh == Refresh::Providers {
            self.refresh_interfaces();
            self.analysis.refresh(&self.ws);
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

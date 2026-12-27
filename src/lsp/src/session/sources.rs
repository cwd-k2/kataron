//! Project discovery and installed providers under editor overlays.
use super::buffers::Edit;
use super::*;
use kataron::source::is_interface;
use kataron_project::{lookup_changed, provider_imports};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Refresh {
    Document,
    Providers,
}

impl Server {
    // Commit a validated revision once. The editable buffer remains
    // authoritative even when interface selection excludes it from ws.
    pub(super) fn apply(&mut self, file: &str, edit: Edit) -> Refresh {
        let path = Path::new(file);
        let mut resolve = self.manifest.is_none() || self.installed.affected(path);
        let old = self.ws.docs.get(file);
        let opening = matches!(edit, Edit::Open(_));
        match edit {
            Edit::Open(buffer) | Edit::Change(buffer) => {
                resolve |= opening && is_interface(path)
                    || old.map_or_else(
                        || !opening || provider_imports(&buffer.doc).next().is_some(),
                        |prior| lookup_changed(path, prior, &buffer.doc),
                    );
                self.ws.docs.insert(file.to_owned(), buffer.doc.clone());
                self.open.insert(file.to_owned(), buffer);
            }
            Edit::Close => {
                self.open.remove(file);
                let disk = kataron_project::read_document(path).ok();
                resolve |= is_interface(path)
                    || old
                        .into_iter()
                        .chain(disk.as_ref())
                        .any(|doc| provider_imports(doc).next().is_some());
                if let Some(doc) = disk {
                    self.ws.docs.insert(file.to_owned(), doc);
                } else {
                    self.ws.docs.remove(file);
                }
            }
            Edit::Save => {}
        }
        if resolve {
            Refresh::Providers
        } else {
            Refresh::Document
        }
    }

    pub(super) fn refresh_interfaces(&mut self) {
        if self.manifest.is_none() {
            self.ws.docs.retain(|file, _| self.open.contains_key(file));
            for file in self.open.keys() {
                if let Err(e) = kataron_project::load_interfaces(&mut self.ws, file) {
                    eprintln!("kataron lsp: {e}");
                }
            }
        }
        self.resolve_installed();
    }

    pub(super) fn load_sources(&mut self) {
        let Some(root) = self.manifest.as_deref().and_then(Path::parent) else {
            return;
        };
        let mut fresh = Workspace::default();
        if let Err(e) = kataron_project::load(&mut fresh, root) {
            eprintln!("kataron lsp: {e}");
            return;
        }
        self.ws.docs = fresh.docs;
        self.resolve_installed();
    }
    // Keep unsaved files authoritative. Only paths selected by imports
    // may enter the workspace from outside the project.
    pub(super) fn resolve_installed(&mut self) {
        let base = self
            .manifest
            .as_deref()
            .and_then(Path::parent)
            .unwrap_or(Path::new("."));
        self.ws.docs.extend(
            self.open
                .iter()
                .map(|(path, buffer)| (path.clone(), buffer.doc.clone())),
        );
        let error = self
            .installed
            .refresh(&mut self.ws, &self.inc, base, |file| {
                self.open.contains_key(file)
            })
            .err()
            .map(|e| e.to_string());
        self.interface_status.update(error);
    }
}

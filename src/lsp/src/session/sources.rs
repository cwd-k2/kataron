//! Project discovery and installed providers under editor overlays.
use super::*;

impl Server {
    pub(super) fn load_sources(&mut self) {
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
        self.interface_error = self
            .installed
            .refresh(&mut self.ws, &self.inc, base, |file| {
                self.open.contains_key(file)
            })
            .err()
            .map(|e| e.to_string());
    }
}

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
        self.installed.retain(|path| self.open.contains_key(path));
        self.resolve_installed();
    }
    // Keep unsaved files authoritative. Only paths selected by imports
    // may enter the workspace from outside the project.
    pub(super) fn resolve_installed(&mut self) {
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
}

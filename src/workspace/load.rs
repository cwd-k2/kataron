//! Recursively load project sources without following directory symlinks.
use super::{Document, Workspace};
use crate::source::is_source;
use std::{fs, io, path::Path};
impl Workspace {
    pub fn load(&mut self, path: &Path) -> io::Result<()> {
        let path = path.canonicalize()?;
        if path.is_dir() {
            for entry in fs::read_dir(path)? {
                let entry = entry?;
                let p = entry.path();
                if entry.file_type()?.is_symlink()
                    || entry.file_name().to_string_lossy().starts_with('.')
                {
                    continue;
                }
                if p.is_dir() {
                    if !matches!(
                        entry.file_name().to_str(),
                        Some("target" | "node_modules" | "local" | "blib" | "vendor")
                    ) {
                        self.load(&p)?
                    }
                } else if is_source(&p) && p.is_file() {
                    self.load(&p)?
                }
            }
        } else {
            let doc = Document::read(&path)?;
            self.docs.insert(path.to_string_lossy().into_owned(), doc);
        }
        Ok(())
    }
}

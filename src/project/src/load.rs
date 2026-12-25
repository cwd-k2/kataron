//! Recursively load project sources without following directory symlinks.
use super::Workspace;
use kataron::source::is_source;
use std::{fs, io, path::Path};

pub fn load(ws: &mut Workspace, path: &Path) -> io::Result<()> {
    let path = path.canonicalize()?;
    if path.is_dir() {
        return load_tree(ws, &path);
    }
    read_file(ws, &path)?;
    crate::load_interfaces(ws, &path.to_string_lossy())
}

/// Read just the named input for operations that do not type-check.
pub fn read_file(ws: &mut Workspace, path: &Path) -> io::Result<()> {
    ws.docs.insert(
        path.to_string_lossy().into_owned(),
        crate::read_document(path)?,
    );
    Ok(())
}

fn load_tree(ws: &mut Workspace, path: &Path) -> io::Result<()> {
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let p = entry.path();
        if entry.file_type()?.is_symlink() || entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if p.is_dir() {
            if !matches!(
                entry.file_name().to_str(),
                Some("target" | "node_modules" | "local" | "blib" | "vendor")
            ) {
                load_tree(ws, &p)?
            }
        } else if is_source(&p) && p.is_file() {
            read_file(ws, &p)?;
        }
    }
    Ok(())
}

//! Filesystem and interpreter discovery. Analysis receives in-memory documents.
mod imports;
mod load;
mod perl_path;
mod pins;
mod providers;
pub mod rules;
mod version;

pub use imports::{interface_package, lookup_changed, provider_imports};
use kataron::{Document, Workspace};
pub use load::{load, read_file};
pub use perl_path::{Installed, PerlPath, load_installed, resolve_imports};
pub use pins::{LOCK, Selection, vendor_interfaces};
pub use providers::{load_interfaces, load_providers};
use std::{io, path::Path};

pub fn read_document(path: &Path) -> io::Result<Document> {
    Document::from_bytes(std::fs::read(path)?)
}

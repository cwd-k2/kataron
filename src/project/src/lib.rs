//! Filesystem and interpreter discovery. Analysis receives in-memory documents.
mod load;
mod perl_path;
mod pins;
mod version;
pub use pins::{LOCK, Selection, vendor_interfaces};
mod providers;
pub mod rules;
use kataron::{Document, Workspace};
pub use load::{load, read_file};
pub use perl_path::{Installed, PerlPath, interface_package, load_installed, provider_imports};
pub use providers::{load_interfaces, load_providers};
use std::{io, path::Path};

pub fn read_document(path: &Path) -> io::Result<Document> {
    Document::from_bytes(std::fs::read(path)?)
}

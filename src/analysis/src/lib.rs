//! Semantic analysis shared by the command-line tools and language server.
mod application;
mod check;
mod extension;
mod index;
pub mod ir;
mod obligation;
mod prelude;
pub mod rules;
pub mod signature;
mod stdlib;

pub mod source;
pub use kataron_syntax as syntax;
pub use kataron_types as types;
use types::subtype;
pub mod workspace;

mod report;
pub use report::*;
pub use syntax::{Document, Span};

pub use workspace::Workspace;

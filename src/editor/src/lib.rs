//! Editor queries over source documents and completed semantic reports.
mod fields;
pub mod highlight;
pub use fields::{FieldGroup, FieldSite, field_group};
use kataron::Document;
mod completion;
mod inspect;
pub mod navigation;
pub use completion::{Category, Completion, complete};
pub use inspect::{Hint, hints, hover, signature};

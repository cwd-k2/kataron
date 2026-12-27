//! Shared static reduction algebra and linked functions.
pub(crate) use crate::types::reduction::*;
pub(crate) type Operators = std::collections::BTreeMap<String, std::sync::Arc<Function>>;

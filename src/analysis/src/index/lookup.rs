//! The checker reads an immutable index. A miss is also a dependency:
//! defining the name later can change resolution, arity, types and effects.
use super::{Function, Index};
use std::{cell::RefCell, collections::BTreeSet};

pub(crate) struct Lookup<'a> {
    definitions: &'a Index,
    reads: RefCell<BTreeSet<String>>,
}
impl<'a> Lookup<'a> {
    pub fn new(definitions: &'a Index) -> Self {
        Self {
            definitions,
            reads: Default::default(),
        }
    }
    pub fn get(&self, key: &str) -> Option<&'a Function> {
        self.reads.borrow_mut().insert(key.to_owned());
        self.definitions.get(key)
    }
    pub fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }
    // Constructor families change only on a global declaration rebuild.
    pub fn keys(&self) -> impl Iterator<Item = &'a String> + use<'a> {
        self.definitions.keys()
    }
    pub fn finish(self) -> BTreeSet<String> {
        self.reads.into_inner()
    }
}

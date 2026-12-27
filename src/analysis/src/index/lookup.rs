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
    pub fn read_module(&self, module: &str) {
        self.reads
            .borrow_mut()
            .insert(super::imports::module_dependency(module));
    }
    pub fn read_type(&self, qualified: &str) {
        self.reads
            .borrow_mut()
            .insert(super::imports::type_dependency(qualified));
    }
    pub fn read_defaults(&self, module: &str) {
        self.reads
            .borrow_mut()
            .insert(super::imports::default_dependency(module));
    }
    pub fn read_class(&self, name: &str) {
        self.reads
            .borrow_mut()
            .insert(super::classes::dependency(name));
    }
    pub fn take(&mut self) -> BTreeSet<String> {
        std::mem::take(self.reads.get_mut())
    }
    pub fn finish(self) -> BTreeSet<String> {
        self.reads.into_inner()
    }
}

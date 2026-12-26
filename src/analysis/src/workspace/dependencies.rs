//! Reverse edges go from a qualified lookup key to the files which read it.
//! Maintain both directions so an edit can discard obsolete dependencies.
use crate::index::Index;
use std::collections::{BTreeMap, BTreeSet};
// The prefix cannot occur in a qualified Perl symbol.
pub(super) fn module_key(module: &str) -> String {
    format!("#module:{module}")
}
type Names = BTreeSet<String>;
#[derive(Default, Clone)]
pub(super) struct Graph {
    by_file: BTreeMap<String, Names>,
    readers: BTreeMap<String, Names>,
}
impl Graph {
    pub fn extend(&mut self, file: &str, names: Names) {
        let old = self.by_file.entry(file.into()).or_default();
        for key in names {
            if old.insert(key.clone()) {
                self.readers.entry(key).or_default().insert(file.into());
            }
        }
    }
    pub fn remove(&mut self, file: &str) {
        if let Some(keys) = self.by_file.remove(file) {
            for key in keys {
                let files = self.readers.get_mut(&key).unwrap();
                files.remove(file);
                if files.is_empty() {
                    self.readers.remove(&key);
                }
            }
        }
    }
    pub fn readers(&self, key: &str) -> impl Iterator<Item = &String> {
        self.readers.get(key).into_iter().flatten()
    }
    pub fn affected<'a>(
        &'a self,
        seeds: impl IntoIterator<Item = &'a str>,
        previous: &'a Index,
        next: &'a Index,
        libraries: &BTreeMap<String, String>,
    ) -> Names {
        let mut providers = BTreeMap::<&str, Vec<&str>>::new();
        for (name, f) in previous.iter().chain(next) {
            providers.entry(&f.def.file).or_default().push(name);
        }
        let mut files = Names::new();
        let mut queue: Vec<_> = seeds.into_iter().collect();
        while let Some(path) = queue.pop() {
            if !files.insert(path.into()) {
                continue;
            }
            if let Some(module) = libraries.get(path) {
                queue.extend(self.readers(&module_key(module)).map(String::as_str));
            }
            for name in providers.get(path).into_iter().flatten() {
                queue.extend(self.readers(name).map(String::as_str));
            }
        }
        files
    }
}

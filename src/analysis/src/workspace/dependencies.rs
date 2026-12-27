//! File ownership and propagation are different. A lookup may affect a
//! single exported summary even though we recheck its whole source file.
use crate::{check::Reads, index::Index};
use std::collections::{BTreeMap, BTreeSet};
type Names = BTreeSet<String>;

#[derive(Default)]
enum Impact {
    #[default]
    Shared,
    Routines(Names),
}

#[derive(Default)]
pub(super) struct Graph {
    by_file: BTreeMap<String, BTreeMap<String, Impact>>,
    readers: BTreeMap<String, Names>,
}
impl Graph {
    pub fn extend(&mut self, file: &str, reads: Reads) {
        self.shared(file, reads.shared);
        let inputs = self.by_file.get_mut(file).unwrap();
        for (owner, keys) in reads.local {
            for key in keys {
                let impact = inputs.entry(key.clone()).or_insert_with(|| {
                    self.readers.entry(key).or_default().insert(file.into());
                    Impact::Routines(Names::new())
                });
                if let Impact::Routines(callers) = impact {
                    callers.insert(owner.clone());
                }
            }
        }
    }
    pub fn shared(&mut self, file: &str, keys: Names) {
        let inputs = self.by_file.entry(file.into()).or_default();
        for key in keys {
            if inputs.insert(key.clone(), Impact::Shared).is_none() {
                self.readers.entry(key).or_default().insert(file.into());
            }
        }
    }
    // An unresolved cycle diagnostic depends on every participant. Keep
    // that component together even on a change to a different routine.
    pub fn cyclic(&mut self, file: &str) {
        if let Some(keys) = self.by_file.get_mut(file) {
            for impact in keys.values_mut() {
                *impact = Impact::Shared;
            }
        }
    }
    pub fn remove(&mut self, file: &str) {
        if let Some(keys) = self.by_file.remove(file) {
            for key in keys.into_keys() {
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
        changed_keys: impl IntoIterator<Item = &'a str>,
        previous: &'a Index,
        // A local update has no fresh export table. Only that path
        // needs to follow whole-module edges on a provider change.
        libraries: Option<&BTreeMap<String, String>>,
    ) -> Names {
        let mut providers = BTreeMap::<&str, Vec<&str>>::new();
        for (name, f) in previous {
            providers.entry(&f.def.file).or_default().push(name);
        }
        let mut files = Names::new();
        let mut seen = BTreeSet::new();
        let mut whole: Vec<_> = seeds.into_iter().collect();
        let mut keys: Vec<_> = changed_keys.into_iter().collect();
        loop {
            while let Some(path) = whole.pop() {
                // Removing a provider bucket consumes all its outgoing
                // edges once, including edges to previously missing names.
                files.insert(path.into());
                if let Some(names) = providers.remove(path) {
                    keys.extend(names);
                }
                if let Some(module) = libraries.and_then(|libs| libs.get(path))
                    && let Some(key) = self
                        .readers
                        .get_key_value(&crate::index::imports::module_dependency(module))
                {
                    keys.push(key.0.as_str());
                }
            }
            let Some(key) = keys.pop() else { break };
            if !seen.insert(key) {
                continue;
            }
            for file in self.readers(key) {
                match &self.by_file[file][key] {
                    Impact::Shared => whole.push(file),
                    Impact::Routines(owners) => {
                        files.insert(file.clone());
                        keys.extend(owners.iter().map(String::as_str));
                    }
                }
            }
        }
        files
    }
}

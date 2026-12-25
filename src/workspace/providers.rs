//! Resolve dependencies of an individual source. Directory scans already
//! include every declaration under their root and need no extra discovery.
use super::{Document, Workspace};
use crate::{
    rules::identifier,
    source::{is_interface, is_source},
};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

pub(crate) fn qualified(name: &str) -> bool {
    name.split("::").all(identifier)
}

impl Document {
    /// Literal module names used to resolve external declarations.
    pub fn provider_imports(&self) -> impl Iterator<Item = &str> {
        self.root()
            .children()
            .into_iter()
            .filter(|n| n.kind() == "use_statement")
            .map(|n| n.get("module"))
            .filter(|name| *name != "Kataron" && qualified(name))
    }
}

// Keep the entry's module roots for imports made by its dependencies.
// Do not walk up to a different project or consult the process cwd.
fn roots(file: &Path) -> Vec<PathBuf> {
    let Some(dir) = file.parent() else {
        return vec![];
    };
    let mut roots = vec![dir.to_owned(), dir.join("lib")];
    if let Some(lib) = dir
        .ancestors()
        .find(|p| p.file_name().is_some_and(|s| s == "lib"))
    {
        if dir != lib {
            roots.push(lib.to_owned());
        }
    } else if dir
        .file_name()
        .is_some_and(|s| s == "bin" || s == "script" || s == "t")
        && let Some(parent) = dir.parent()
    {
        roots.push(parent.join("lib"));
    }
    roots
}

fn local(root: &Path, rel: &Path) -> Option<PathBuf> {
    let file = root.join(rel);
    if !file.is_file() {
        return None;
    }
    let path = file.canonicalize().ok()?;
    (path == file).then_some(path)
}

fn installed(inc: &[String], rel: &Path) -> Option<PathBuf> {
    inc.iter()
        .map(|dir| Path::new(dir).join(rel))
        .find(|p| p.is_file())
        .and_then(|p| p.canonicalize().ok())
}

fn perl_provider(path: &Path) -> Option<Document> {
    let src = fs::read_to_string(path).ok()?;
    if !src.contains("Kataron") {
        return None;
    }
    let doc = Document::new(src);
    doc.root()
        .children()
        .iter()
        .any(|n| n.kind() == "use_statement" && n.get("module") == "Kataron")
        .then_some(doc)
}

fn adjacent(path: &Path) -> Option<PathBuf> {
    if !is_source(path) || is_interface(path) {
        return None;
    }
    let file = path.with_extension("pt");
    local(path.parent()?, Path::new(file.file_name()?))
}

struct Search<'a> {
    dirs: Vec<PathBuf>,
    inc: &'a [String],
    check: bool,
}

impl Search<'_> {
    fn dependencies(&self, path: &Path, doc: &Document) -> Vec<PathBuf> {
        let mut found = Vec::new();
        if self.check {
            found.extend(adjacent(path));
        }
        for name in doc.provider_imports() {
            let module = PathBuf::from(name.replace("::", "/"));
            if self.check {
                let rel = module.with_extension("pt");
                found.extend(
                    self.dirs
                        .iter()
                        .find_map(|dir| local(dir, &rel))
                        .or_else(|| installed(self.inc, &rel)),
                );
            }
            if !self.inc.is_empty() {
                found.extend(installed(self.inc, &module.with_extension("pm")));
            }
        }
        found
    }
}

impl Workspace {
    /// Load declarations for an existing file or an unsaved editor buffer.
    pub fn load_interfaces(&mut self, file: &str) -> io::Result<()> {
        self.load_providers(file, &[], true)
    }

    /// Only Perl's import filter supplies @INC. Ordinary static analysis never
    /// follows installed implementations or executes the module loader.
    pub(crate) fn load_providers(
        &mut self,
        file: &str,
        inc: &[String],
        check: bool,
    ) -> io::Result<()> {
        let entry = Path::new(file);
        let absolute = entry
            .canonicalize()
            .or_else(|_| std::path::absolute(entry))?;
        let search = Search {
            dirs: roots(&absolute),
            inc,
            check,
        };
        let mut seen = BTreeSet::from([absolute.clone()]);
        let mut pending = vec![file.to_owned()];
        while let Some(key) = pending.pop() {
            let Some(doc) = self.docs.get(&key) else {
                continue;
            };
            let path = if key == file {
                absolute.as_path()
            } else {
                Path::new(&key)
            };
            for path in search.dependencies(path, doc) {
                if !seen.insert(path.clone()) {
                    continue;
                }
                let key = path.to_string_lossy().into_owned();
                if !self.docs.contains_key(&key) {
                    let doc = if is_interface(&path) {
                        Document::read(&path).map_err(|e| {
                            io::Error::new(e.kind(), format!("{}: {e}", path.display()))
                        })?
                    } else if let Some(doc) = perl_provider(&path) {
                        doc
                    } else {
                        continue;
                    };
                    self.docs.insert(key.clone(), doc);
                }
                pending.push(key);
            }
        }
        Ok(())
    }
}

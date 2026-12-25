//! Resolve local dependencies for a single source. The Perl filter can
//! additionally read Kataron-enabled .pm files from its own interpreter.
use super::{Document, PerlPath, Workspace};
use crate::source::{is_interface, is_source};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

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
    inc: Option<&'a PerlPath>,
    check: bool,
}

impl Search<'_> {
    fn dependencies(&self, path: &Path, doc: &Document, entry: bool) -> Vec<PathBuf> {
        let mut found = Vec::new();
        if self.check && entry {
            found.extend(adjacent(path));
        }
        super::perl_path::modules(doc, Path::new("."), &[], |name, extra| {
            let module = PathBuf::from(name.replace("::", "/"));
            if self.check {
                let rel = module.with_extension("pt");
                found.extend(self.dirs.iter().find_map(|dir| local(dir, &rel)));
            }
            if let Some(inc) = self.inc {
                found.extend(inc.find(&module.with_extension("pm"), extra));
            }
        });
        found
    }
}

impl Workspace {
    /// Load declarations for an existing file or an unsaved editor buffer.
    pub fn load_interfaces(&mut self, file: &str) -> io::Result<()> {
        self.load_providers(file, None, true)
    }

    /// Only the import filter follows installed Perl implementations.
    pub(crate) fn load_providers(
        &mut self,
        file: &str,
        inc: Option<&PerlPath>,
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
            for path in search.dependencies(path, doc, key == file) {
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

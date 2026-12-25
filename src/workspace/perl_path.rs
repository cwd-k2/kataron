//! Perl's directory search path, separate from project source discovery.
//! Only literal module names become relative .pt paths. Never require a
//! module or recursively index an installed library directory.
use super::{Document, Workspace};
use crate::{
    extension,
    source::{is_interface, module_name},
    syntax::Expr,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, io,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Default)]
pub struct PerlPath {
    dirs: Vec<PathBuf>,
}

impl PerlPath {
    /// Ask the selected interpreter once. No project text, startup modules,
    /// sitecustomize, or user-provided Perl options enter this program.
    pub fn discover(include: &[String]) -> Self {
        let output = Command::new("perl")
            .env_remove("PERL5OPT")
            .env_remove("PERL_UNICODE")
            .env_remove("PERLIO")
            .arg("-f")
            .args(include.iter().map(|dir| format!("-I{dir}")))
            .args(["-e", r#"print join "\0", grep { defined && !ref } @INC"#])
            .output();
        if let Ok(output) = output
            && output.status.success()
            && let Ok(raw) = String::from_utf8(output.stdout)
        {
            return Self::from_dirs(raw.split('\0'));
        }
        // Standalone binaries also work on a machine without Perl.
        let mut dirs: Vec<_> = include.iter().map(PathBuf::from).collect();
        if let Some(paths) = env::var_os("PERL5LIB").or_else(|| env::var_os("PERLLIB")) {
            dirs.extend(env::split_paths(&paths).filter(|p| !p.as_os_str().is_empty()));
        }
        Self { dirs }
    }

    pub(crate) fn from_dirs<'a>(dirs: impl IntoIterator<Item = &'a str>) -> Self {
        Self {
            dirs: dirs
                .into_iter()
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .collect(),
        }
    }

    pub(crate) fn find(&self, rel: &Path, extra: &[PathBuf]) -> Option<PathBuf> {
        extra
            .iter()
            .chain(&self.dirs)
            .map(|dir| dir.join(rel))
            .find(|p| p.is_file())
            .and_then(|p| p.canonicalize().ok())
    }
}

fn literal_dirs(n: Expr<'_>, base: &Path) -> Option<Vec<PathBuf>> {
    let mut dirs = Vec::new();
    for arg in n.children().into_iter().skip(1).flat_map(Expr::list) {
        if arg.kind() == "quoted_word_list" {
            dirs.extend(arg.get("content").split_whitespace().map(|s| base.join(s)));
        } else {
            dirs.push(base.join(extension::literal(arg)?));
        }
    }
    Some(dirs)
}

impl Document {
    fn uses(&self) -> impl Iterator<Item = Expr<'_>> {
        self.root().children().into_iter().filter(|n| {
            n.kind() == "use_statement"
                && n.get("module") != "Kataron"
                && module_name(n.get("module"))
        })
    }

    /// Import arguments only change discovery when they change search roots.
    pub fn provider_imports(&self) -> impl Iterator<Item = &str> {
        self.uses().map(|n| {
            if n.get("module") == "lib" {
                n.text()
            } else {
                n.get("module")
            }
        })
    }

    pub(crate) fn modules(
        &self,
        base: &Path,
        inherited: &[PathBuf],
        mut visit: impl FnMut(&str, &[PathBuf]),
    ) {
        let mut paths = inherited.to_vec();
        for n in self.uses() {
            let module = n.get("module");
            if module == "lib" {
                if let Some(dirs) = literal_dirs(n, base) {
                    paths.splice(..0, dirs);
                }
            } else {
                visit(module, &paths);
            }
        }
    }

    pub fn interface_package(&self) -> Option<&str> {
        self.root()
            .children()
            .into_iter()
            .find(|n| n.kind() == "package_statement")
            .map(|n| n.get("name"))
    }
}

impl Workspace {
    /// Run after all local inputs and editor overlays are known, so a local
    /// declaration wins even when its file name differs from the package.
    pub fn load_installed(&mut self, inc: &PerlPath, base: &Path) -> io::Result<BTreeSet<String>> {
        let local: BTreeSet<_> = self
            .docs
            .iter()
            .filter(|(p, _)| is_interface(p))
            .filter_map(|(_, d)| d.interface_package().map(str::to_owned))
            .collect();
        let mut searched = BTreeSet::new();
        let mut pending = Vec::new();
        let mut collect = |doc: &Document, inherited: &[PathBuf], pending: &mut Vec<_>| {
            doc.modules(base, inherited, |name, extra| {
                if local.contains(name) || !searched.insert((name.to_owned(), extra.to_vec())) {
                    return;
                }
                let rel = PathBuf::from(name.replace("::", "/")).with_extension("pt");
                if let Some(path) = inc.find(&rel, extra).filter(|p| is_interface(p)) {
                    pending.push((path, extra.to_vec()));
                }
            });
        };
        for doc in self.docs.values() {
            collect(doc, &[], &mut pending);
        }
        // Commit the external set only after every selected file was read.
        let mut loaded = BTreeMap::new();
        while let Some((path, inherited)) = pending.pop() {
            let key = path.to_string_lossy().into_owned();
            if self.docs.contains_key(&key) || loaded.contains_key(&key) {
                continue;
            }
            let doc = Document::read(&path)
                .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
            collect(&doc, &inherited, &mut pending);
            loaded.insert(key, doc);
        }
        let files = loaded.keys().cloned().collect();
        self.docs.append(&mut loaded);
        Ok(files)
    }
}

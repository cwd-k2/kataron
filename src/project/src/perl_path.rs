//! Perl's directory search path, separate from project source discovery.
//! Only literal module names become relative .pt paths. Never require a
//! module or recursively index an installed library directory.
use super::{Document, Workspace};
use kataron::{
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
        // The standalone executable also works on a machine without Perl.
        let mut dirs: Vec<_> = include.iter().map(PathBuf::from).collect();
        if let Some(paths) = env::var_os("PERL5LIB").or_else(|| env::var_os("PERLLIB")) {
            dirs.extend(env::split_paths(&paths).filter(|p| !p.as_os_str().is_empty()));
        }
        Self { dirs }
    }

    pub fn from_dirs<'a>(dirs: impl IntoIterator<Item = &'a str>) -> Self {
        Self {
            dirs: dirs
                .into_iter()
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .collect(),
        }
    }

    pub(crate) fn find(&self, rel: &Path, extra: &[PathBuf]) -> Option<PathBuf> {
        self.lookup(rel, extra, |_| {})
    }

    fn lookup(
        &self,
        rel: &Path,
        extra: &[PathBuf],
        mut visit: impl FnMut(&Path),
    ) -> Option<PathBuf> {
        for dir in extra.iter().chain(&self.dirs) {
            let candidate = dir.join(rel);
            visit(&candidate);
            if candidate.is_file() {
                return candidate.canonicalize().ok();
            }
        }
        None
    }
}

fn literal_dirs(n: Expr<'_>, base: &Path) -> Option<Vec<PathBuf>> {
    let mut dirs = Vec::new();
    for arg in n.children().into_iter().skip(1).flat_map(Expr::list) {
        if arg.kind() == "quoted_word_list" {
            dirs.extend(arg.get("content").split_whitespace().map(|s| base.join(s)));
        } else {
            dirs.push(base.join(kataron::source::literal(arg)?));
        }
    }
    Some(dirs)
}

fn uses(doc: &Document) -> impl Iterator<Item = Expr<'_>> {
    doc.root().children().into_iter().filter(|n| {
        n.kind() == "use_statement" && n.get("module") != "Kataron" && module_name(n.get("module"))
    })
}

/// Import arguments only change discovery when they change search roots.
pub fn provider_imports(doc: &Document) -> impl Iterator<Item = &str> {
    uses(doc).map(|n| {
        if n.get("module") == "lib" {
            n.text()
        } else {
            n.get("module")
        }
    })
}

pub(super) fn modules(
    doc: &Document,
    base: &Path,
    inherited: &[PathBuf],
    mut visit: impl FnMut(&str, &[PathBuf]),
) {
    let mut paths = inherited.to_vec();
    for n in uses(doc) {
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

pub fn interface_package(doc: &Document) -> Option<&str> {
    doc.root()
        .children()
        .into_iter()
        .find(|n| n.kind() == "package_statement")
        .map(|n| n.get("name"))
}

/// An import depends on its provider and every earlier miss. A newly
/// created override must invalidate the same decision as deleting a hit.
#[derive(Default)]
pub struct Installed {
    files: BTreeSet<String>,
    candidates: BTreeSet<PathBuf>,
}

fn candidate_key(path: &Path) -> PathBuf {
    // Resolve existing ancestors even if a package directory is still missing.
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    for parent in absolute.ancestors().skip(1) {
        if let Ok(base) = parent.canonicalize() {
            return base.join(absolute.strip_prefix(parent).unwrap());
        }
    }
    absolute
}

impl Installed {
    pub fn contains(&self, file: &str) -> bool {
        self.files.contains(file)
    }

    pub fn candidates(&self) -> &BTreeSet<PathBuf> {
        &self.candidates
    }

    pub fn affected(&self, path: &Path) -> bool {
        self.candidates.contains(&candidate_key(path))
            || self.files.contains(path.to_string_lossy().as_ref())
            || path
                .canonicalize()
                .is_ok_and(|p| self.files.contains(p.to_string_lossy().as_ref()))
    }

    /// Re-resolve against local inputs and overlays only. On read failure
    /// retain search paths for repair. A failed pin must not silently fall
    /// back to definitions selected for a previous release.
    pub fn refresh(
        &mut self,
        ws: &mut Workspace,
        inc: &PerlPath,
        base: &Path,
        open: impl Fn(&str) -> bool,
    ) -> io::Result<()> {
        let mut previous = BTreeMap::new();
        for file in &self.files {
            if !open(file)
                && let Some(doc) = ws.docs.remove(file)
            {
                previous.insert(file.clone(), doc);
            }
        }
        match load_installed(ws, inc, base) {
            Ok(mut next) => {
                next.files
                    .extend(self.files.iter().filter(|p| open(p)).cloned());
                *self = next;
                Ok(())
            }
            Err(err) => {
                let lock = base.join(crate::LOCK);
                self.candidates.insert(candidate_key(&lock));
                if lock.exists() {
                    self.files.retain(|f| open(f));
                } else {
                    ws.docs.append(&mut previous);
                }
                Err(err)
            }
        }
    }
}

/// Run after all local inputs and editor overlays are known, so a local
/// declaration wins even when its file name differs from the package.
pub fn load_installed(ws: &mut Workspace, inc: &PerlPath, base: &Path) -> io::Result<Installed> {
    let local: BTreeSet<_> = ws
        .docs
        .iter()
        .filter(|(p, _)| is_interface(p))
        .filter_map(|(_, d)| interface_package(d).map(str::to_owned))
        .collect();
    let pins = crate::pins::Pins::read(base)?;
    let mut candidates = BTreeSet::from([candidate_key(&base.join(crate::LOCK))]);
    let mut selected = BTreeMap::new();
    let mut error = None;
    let mut searched = BTreeSet::new();
    let mut pending = Vec::new();
    let mut collect = |doc: &Document, inherited: &[PathBuf], pending: &mut Vec<_>| {
        modules(doc, base, inherited, |name, extra| {
            if local.contains(name) || !searched.insert((name.to_owned(), extra.to_vec())) {
                return;
            }
            match pins.resolve(name) {
                Ok(Some(path)) => {
                    candidates.insert(path.to_owned());
                    selected.insert(path.to_owned(), name.to_owned());
                    pending.push((path.to_owned(), extra.to_vec()));
                    return;
                }
                Err(e) => {
                    error = Some(e);
                    return;
                }
                Ok(None) => {}
            }
            let rel = PathBuf::from(name.replace("::", "/")).with_extension("pt");
            if let Some(path) = inc
                .lookup(&rel, extra, |p| {
                    candidates.insert(candidate_key(p));
                })
                .filter(|p| is_interface(p))
            {
                pending.push((path, extra.to_vec()));
            }
        });
    };
    for doc in ws.docs.values() {
        collect(doc, &[], &mut pending);
    }
    // Commit the external set only after every selected file was read.
    let mut loaded = BTreeMap::new();
    while let Some((path, inherited)) = pending.pop() {
        let key = path.to_string_lossy().into_owned();
        if ws.docs.contains_key(&key) || loaded.contains_key(&key) {
            continue;
        }
        let doc = crate::read_document(&path)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
        collect(&doc, &inherited, &mut pending);
        loaded.insert(key, doc);
    }
    if let Some(e) = error {
        return Err(e);
    }
    for (path, expected) in selected {
        let key = path.to_string_lossy();
        if loaded
            .get(key.as_ref())
            .or_else(|| ws.docs.get(key.as_ref()))
            .and_then(interface_package)
            != Some(expected.as_str())
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}: expected package {expected}", path.display()),
            ));
        }
    }
    let files = loaded.keys().cloned().collect();
    ws.docs.append(&mut loaded);
    Ok(Installed { files, candidates })
}

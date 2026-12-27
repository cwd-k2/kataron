//! Read import dependencies from a document. Inspect only the syntax,
//! without probing the filesystem or starting a Perl interpreter.
use kataron::{
    Document,
    source::{is_interface, module_name},
    syntax::Expr,
};
use std::path::{Path, PathBuf};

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

/// Only changes to a use path, a provider name, or a declared interface
/// package require a fresh lookup. The caller owns the overlay lifecycle.
pub fn lookup_changed(path: &Path, old: &Document, new: &Document) -> bool {
    !provider_imports(old).eq(provider_imports(new))
        || is_interface(path) && interface_package(old) != interface_package(new)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_tracks_search_inputs_instead_of_body_edits() {
        let source = Path::new("Demo.pm");
        let interface = Path::new("Demo.pt");
        let doc = |s: &str| Document::new(s.to_owned());
        let old = doc("package A; use lib 'one'; use Demo qw(x); 1;");
        let body = doc("package A; use lib 'one'; use Demo qw(y); 2;");
        let name = doc("package B; use lib 'one'; use Demo qw(x); 1;");
        assert!(!lookup_changed(source, &old, &body));
        assert!(!lookup_changed(source, &old, &name));
        assert!(lookup_changed(interface, &old, &name));
        for edit in [
            "use lib 'two'; use Demo;",
            "use lib 'one'; use Other;",
            "use lib 'one';",
        ] {
            assert!(lookup_changed(source, &old, &doc(edit)), "{edit}");
        }
    }
}

//! Read-only interfaces to local type providers. Resolve dependencies from
//! literal declarations. Loading a project never invokes Perl's import().
mod validate;
use crate::{Document, Report, Symbol, index, signature, syntax::Expr, types::Names};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, LazyLock};
pub(crate) use validate::validate;
pub use validate::validate_interface;

#[derive(Default)]
pub(crate) struct Library {
    names: Names,
    symbols: BTreeMap<String, Symbol>,
    public: BTreeSet<String>,
    defaults: BTreeSet<String>,
    listed: bool,
    static_exports: bool,
    standalone: bool,
    exports: BTreeSet<String>,
}
#[derive(Default)]
pub(crate) struct Libraries {
    pub classes: Names,
    pub layouts: std::sync::Arc<index::classes::Layouts>,
    pub modules: BTreeMap<String, Arc<Library>>,
}
impl Libraries {
    pub(crate) fn standalone(&self, module: &str, args: Option<&ImportArguments<'_>>) -> bool {
        let Some(lib) = self.modules.get(module).filter(|lib| lib.standalone) else {
            return false;
        };
        match args {
            None => !lib.defaults.is_empty(),
            Some(args) => {
                args.replaceable.is_some()
                    && !args.names.is_empty()
                    && args
                        .names
                        .iter()
                        .all(|(name, _)| lib.public.contains(*name))
            }
        }
    }

    // Relinking already rebuilt every public interface, including
    // re-exports. Invalidate a whole import only when its visibility or
    // resolution could change. A value or source location has its own key.
    pub(crate) fn changed_exports(&self, next: &Self, keys: &mut BTreeSet<String>) {
        use index::imports::{default_dependency, module_dependency, type_dependency};
        for (module, old) in &self.modules {
            let Some(new) = next.modules.get(module).filter(|new| {
                old.listed == new.listed
                    && old.static_exports == new.static_exports
                    && old.public == new.public
                    && old.defaults == new.defaults
                    && old.exports == new.exports
                    && old.names.keys().eq(new.names.keys())
            }) else {
                keys.insert(module_dependency(module));
                continue;
            };
            for name in &old.public {
                if old.names.get(name) != new.names.get(name)
                    || old.symbols.get(name) != new.symbols.get(name)
                {
                    keys.insert(type_dependency(&format!("{module}::{name}")));
                    if old.defaults.contains(name) {
                        keys.insert(default_dependency(module));
                    }
                }
            }
        }
        for module in next
            .modules
            .keys()
            .filter(|n| !self.modules.contains_key(*n))
        {
            keys.insert(module_dependency(module));
        }
    }

    pub fn from_docs(docs: &BTreeMap<String, Document>) -> Self {
        let mut libs = Self {
            modules: STANDARD.modules.clone(),
            ..Default::default()
        };
        for (path, doc) in docs {
            index::classes::declare(path, doc.root(), &mut libs.classes);
        }
        libs
    }
}

pub(crate) fn library(root: Expr<'_>) -> Option<&str> {
    if root.contracts().is_none_or(|c| c.terms.is_empty())
        && !root
            .children()
            .into_iter()
            .any(|n| export_list(n).is_some())
    {
        return None;
    }
    root.children()
        .into_iter()
        .find(|n| n.kind() == "package_statement")
        .map(|n| n.get("name"))
}

pub(crate) fn export_list(n: Expr<'_>) -> Option<(bool, Expr<'_>)> {
    if n.kind() != "expression_statement" {
        return None;
    }
    let assign = n.first()?;
    let left = assign.field("left")?;
    let key = left.field("variable").unwrap_or(left).text();
    if !matches!(key, "@EXPORT" | "@EXPORT_OK") || assign.get("operator") != "=" {
        return None;
    }
    let rhs = assign.field("right")?;
    if rhs.kind() != "quoted_word_list" {
        return None;
    }
    let words = rhs.field("content")?;
    Some((key == "@EXPORT", words))
}

pub(crate) fn populate<'a>(
    libs: &mut Libraries,
    docs: impl Iterator<Item = (&'a String, &'a Document)>,
    rules: &crate::rules::Rules,
    reports: &mut crate::Reports,
    bindings: &mut BTreeMap<String, index::Bindings<'a>>,
) {
    let mut pending = BTreeMap::new();
    for (path, doc) in docs {
        if let Some(pkg) = library(doc.root()) {
            pending.insert(pkg, (path, doc.root()));
        }
    }
    // Resolve bottom up. Do not invent a declaration to break a cycle.
    while !pending.is_empty() {
        let ready = pending
            .iter()
            .filter_map(|(&pkg, (_, root))| {
                (!root
                    .children()
                    .iter()
                    .any(|n| n.kind() == "use_statement" && pending.contains_key(n.get("module"))))
                .then_some(pkg)
            })
            .collect::<Vec<_>>();
        if ready.is_empty() {
            break;
        }
        for pkg in ready {
            let (path, root) = pending.remove(pkg).unwrap();
            let report = reports.entry(path.clone()).or_default();
            let bound = index::bind(path, root, report, libs, rules);
            let names = bound.packages.get(pkg).cloned().unwrap_or_default();
            bindings.insert(path.clone(), bound);
            publish(libs, path, root, pkg, names, report);
        }
    }
}
pub(crate) fn publish(
    libs: &mut Libraries,
    path: &str,
    root: Expr<'_>,
    pkg: &str,
    names: Names,
    report: &Report,
) {
    let mut lib = Library {
        static_exports: crate::source::is_interface(path)
            || names.keys().any(|n| {
                !n.starts_with("__")
                    && !n.starts_with('#')
                    && !matches!(
                        names[n].body,
                        crate::types::Ty::Object(_) | crate::types::Ty::Generic(..)
                    )
            })
            || uses(root, pkg)
                .any(|n| n.get("module") == crate::stdlib::dispatch::DISPATCH.exporter),
        names,
        ..Default::default()
    };

    for (default, words) in root.children().into_iter().filter_map(export_list) {
        lib.listed = true;
        lib.exports
            .extend(words.text().split_whitespace().map(str::to_owned));
        for key in words
            .text()
            .split_whitespace()
            .filter(|s| lib.names.contains_key(*s))
        {
            lib.public.insert(key.into());
            if default {
                lib.defaults.insert(key.into());
            }
        }
    }
    // A partial interface can describe executable Perl. Require a closed
    // set of static exports before omitting any runtime import.
    lib.standalone = crate::source::is_interface(path)
        && !lib.public.is_empty()
        && lib.public == lib.exports
        && !root
            .children()
            .iter()
            .any(|n| n.kind() == "subroutine_declaration_statement");
    // Re-exports refer to the importing package. Another package in this
    // file may bind the same short name to a different declaration.
    if let Some(imports) = report.package_types(pkg) {
        for key in &lib.public {
            if let Some(symbol) = imports.get(key) {
                lib.symbols.insert(key.clone(), symbol.clone());
            }
        }
    }
    for sym in &report.symbols {
        if sym.declaration && lib.public.contains(&sym.name) {
            lib.symbols.insert(sym.name.clone(), sym.clone());
        }
    }
    libs.modules.insert(pkg.into(), Arc::new(lib));
}
pub(crate) fn uses<'a>(root: Expr<'a>, package: &'a str) -> impl Iterator<Item = Expr<'a>> {
    root.module_items()
        .into_iter()
        .filter_map(move |(pkg, n)| (pkg == package && n.kind() == "use_statement").then_some(n))
}
pub(crate) fn imports(root: Expr<'_>, package: &str, libs: &Libraries, out: &mut Report) -> Names {
    let mut local = Names::new();
    let mut ambiguous = BTreeSet::new();
    for n in uses(root, package) {
        let module = n.get("module");
        let Some(lib) = libs.modules.get(module) else {
            continue;
        };
        let qw = n.child("quoted_word_list");
        let keys = match import_list(n) {
            Some(items) => items.into_iter().map(|(name, _)| name).collect::<Vec<_>>(),
            None => lib.defaults.iter().map(String::as_str).collect(),
        };
        let mut bind = |key: &str, name: String| {
            if local.contains_key(&name) {
                if !name.contains("::") && ambiguous.insert(name.clone()) {
                    out.emit(
                        n.span(),
                        "DuplicateDefinition",
                        format!("ambiguous static import {name}"),
                    )
                }
                return;
            }
            local.insert(name.clone(), lib.names[key].clone());
            if let Some(s) = lib.symbols.get(key) {
                let sym = Symbol {
                    name: name.clone(),
                    declaration: false,
                    ..s.clone()
                };
                std::sync::Arc::make_mut(&mut out.package_types)
                    .entry(package.into())
                    .or_default()
                    .insert(name, sym);
            }
        };
        for key in &lib.public {
            bind(key, format!("{module}::{key}"))
        }
        for key in keys.iter().filter(|k| lib.public.contains(**k)) {
            bind(key, (*key).into())
        }
        for key in keys {
            if !lib.public.contains(key)
                && (lib.names.contains_key(key) || lib.listed && !lib.exports.contains(key))
            {
                if !lib.static_exports {
                    out.emit(
                        qw.unwrap_or(n).span(),
                        "Unchecked",
                        format!("dynamic import {module}::{key}"),
                    );
                    continue;
                }
                out.blocked_imports
                    .insert((n.span().start, key.to_string()));
                out.emit(
                    qw.unwrap_or(n).span(),
                    "InvalidType",
                    format!("no exported symbol {module}::{key}"),
                )
            }
        }
    }
    // An ambiguous import grants no premise and has no navigation target.
    // Keep the qualified exports available regardless of import order.
    for name in ambiguous {
        local.remove(&name);
        if let Some(symbols) = Arc::make_mut(&mut out.package_types).get_mut(package) {
            symbols.remove(&name);
        }
    }
    local
}

pub fn literal(n: Expr<'_>) -> Option<&str> {
    let s = n.text();
    match n.kind() {
        "autoquoted_bareword" => Some(s),
        "string_literal" | "interpolated_string_literal"
            if s.len() >= 2
                && (s.starts_with('\'') && s.ends_with('\'')
                    || s.starts_with('"') && s.ends_with('"') && !s.contains(['$', '@']))
                && !s.contains('\\') =>
        {
            Some(&s[1..s.len() - 1])
        }
        _ => None,
    }
}
pub(crate) fn valid_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_uppercase())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && signature::value(name, &Names::new()).is_err()
}

/// None selects the default exports. An empty or computed argument list
/// never imports defaults. Retain token ranges for navigation and rename.
pub(crate) fn import_list(n: Expr<'_>) -> Option<Vec<(&str, crate::Span)>> {
    import_arguments(n).map(|args| args.names)
}

pub struct ImportArguments<'a> {
    pub names: Vec<(&'a str, crate::Span)>,
    // Only wholly literal requests can be rewritten without dropping
    // evaluation of a dynamic import argument.
    pub replaceable: Option<crate::Span>,
}
/// Perl passes only the list following a possible VERSION to import().
/// Keep the version outside any span the emitter can rewrite.
pub(crate) fn import_values(n: Expr<'_>) -> Vec<Expr<'_>> {
    let skip = 1 + usize::from(n.field("version").is_some());
    let mut args = n.children();
    args.drain(..skip.min(args.len()));
    args
}

pub fn import_arguments(n: Expr<'_>) -> Option<ImportArguments<'_>> {
    let opaque = || {
        Some(ImportArguments {
            names: vec![],
            replaceable: None,
        })
    };
    // An unimport request must never introduce new bindings.
    if n.text().starts_with("no") || crate::stdlib::dispatch::DISPATCH.no_imports(n.get("module")) {
        return opaque();
    }
    let values = import_values(n);
    if crate::stdlib::providers::PROVIDERS
        .configured_defaults
        .contains(n.get("module"))
    {
        // A nonempty literal configuration invokes import with the default
        // export set. Never interpret a domain or directory as a symbol.
        let mut payload = values.iter().flat_map(|v| v.list()).peekable();
        if values.is_empty() {
            return None;
        }
        if payload.peek().is_none()
            || !payload.all(|arg| {
                literal(arg).is_some()
                    || arg.kind() == "quoted_word_list" && !arg.get("content").trim().is_empty()
            })
        {
            return opaque();
        }
        return None;
    }
    let mut replaceable = Some(values.first()?.span().start..values.last()?.span().end);
    let mut names = vec![];
    for arg in values.iter().flat_map(|v| v.list()) {
        if arg.kind() == "quoted_word_list" {
            if let Some(content) = arg.field("content") {
                names.extend(words(content));
            }
        } else if matches!(arg.kind(), "string_literal" | "interpolated_string_literal") {
            if let Some(name) = literal(arg).filter(|s| crate::source::identifier(s)) {
                names.push((name, arg.span().start + 1..arg.span().end - 1))
            } else {
                replaceable = None;
            }
        } else {
            replaceable = None;
        }
    }
    Some(ImportArguments { names, replaceable })
}
pub(crate) fn words(content: Expr<'_>) -> Vec<(&str, crate::Span)> {
    let mut offset = 0;
    content
        .text()
        .split_whitespace()
        .map(|word| {
            offset += content.text()[offset..].find(word).unwrap();
            let start = content.span().start + offset;
            offset += word.len();
            (word, start..start + word.len())
        })
        .collect()
}

// Bootstrap in an empty environment. The regular workspace inherits only
// module handles, so its own declarations cannot mutate trusted operators.
pub(crate) static STANDARD: LazyLock<Libraries> = LazyLock::new(|| {
    let docs = kataron_models::STATIC_LIBRARY
        .iter()
        .map(|source| {
            let doc = Document::new((*source).into());
            let pkg = library(doc.root()).expect("missing static package");
            (format!("{pkg}.pt"), doc)
        })
        .collect::<BTreeMap<_, _>>();
    let mut libs = Libraries::default();
    let mut reports = crate::Reports::new();
    populate(
        &mut libs,
        docs.iter(),
        &Default::default(),
        &mut reports,
        &mut BTreeMap::new(),
    );
    for (path, report) in reports {
        assert!(report.issues().is_empty(), "{path}: {:?}", report.issues());
    }
    assert_eq!(
        libs.modules.len(),
        docs.len(),
        "static library dependency cycle"
    );
    libs
});

impl Libraries {
    pub(crate) fn operators(&self) -> crate::types::reduction::Operators {
        let mut ops = crate::types::reduction::Operators::new();
        for (pkg, lib) in &self.modules {
            for name in &lib.public {
                if let crate::types::Ty::Static(term) = &lib.names[name].body
                    && let crate::types::Static::Constant(crate::types::reduction::Value::Function(
                        f,
                    )) = term.as_ref()
                {
                    ops.insert(format!("{pkg}::{name}"), f.clone());
                }
            }
        }
        ops
    }
}

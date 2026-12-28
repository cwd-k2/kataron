//! Read-only queries for consumers of the final solve. The mutable index,
//! rule engine and dependency graph do not cross the analysis boundary.
use super::{Document, Index, Reports, index, inference};
use crate::{
    ir::Program,
    syntax::Expr,
    types::{Names, Sig},
};
use std::collections::BTreeMap;

pub struct Checked<'a> {
    pub docs: &'a BTreeMap<String, Document>,
    pub(super) sources: &'a BTreeMap<String, Document>,
    pub reports: &'a Reports,
    pub(super) libraries: &'a crate::extension::Libraries,
    pub(super) resolved: &'a Index,
    pub(super) batch: &'a inference::Batch<'a>,
}

pub struct Routine<'a> {
    pub name: String,
    pub site: Expr<'a>,
    pub signature: &'a Sig,
    pub annotated: bool,
    pub minimum: usize,
}

impl<'a> Checked<'a> {
    /// Diagnostic offsets refer to the original buffers. Rejected interfaces
    /// have empty documents in the view used for binding and inference.
    pub fn source_position(&self, file: &str, offset: usize) -> (usize, usize) {
        self.sources[file].position(offset)
    }

    pub fn annotations(&self, file: &str) -> &index::Annotations {
        &self.batch.scopes[file].explicit.annotations
    }
    pub fn program(&self, file: &str) -> &Program<'a> {
        &self.batch.programs[file]
    }
    pub fn names(&self, file: &str, package: &str) -> Option<&Names> {
        self.batch.scopes.get(file)?.explicit.packages.get(package)
    }
    pub fn has_function(&self, name: &str) -> bool {
        self.resolved.contains_key(name)
    }

    /// A matching Perl implementation may have initialization effects
    /// even when every requested name is static.
    pub fn standalone_import(
        &self,
        node: Expr<'_>,
        args: Option<&crate::source::ImportArguments<'_>>,
    ) -> bool {
        let module = node.get("module");
        node.field("version").is_none()
            && self.libraries.standalone(module, args)
            && !self.batch.scopes.iter().any(|(file, scope)| {
                file.ends_with(".pm") && scope.explicit.packages.contains_key(module)
            })
    }

    /// Only an explicit hash layout supports structural validation. Native
    /// class fields and external interfaces have opaque representations.
    pub fn layout(&self, name: &str, args: &[crate::types::Ty]) -> Option<crate::types::Ty> {
        self.libraries.layouts.hash_layout(name)?.specialize(args)
    }

    /// Source bodies keep their own locations even when a .pt supplies the
    /// public signature. Exclude forward declarations and synthetic members.
    pub fn definitions(&self) -> impl Iterator<Item = (&str, String, crate::Span)> {
        self.batch.scopes.iter().flat_map(|(&file, scope)| {
            scope.sites.iter().filter_map(move |&(package, site)| {
                site.field("body")?;
                let name = index::qualify(package, site.field("name")?.text());
                Some((file, name, site.span()))
            })
        })
    }

    /// Pair each declaration with its actual definition, including its location.
    pub fn routines(&self, file: &str) -> impl Iterator<Item = Routine<'_>> {
        self.batch.scopes[file]
            .sites
            .iter()
            .copied()
            .filter_map(move |(pkg, site)| {
                let ident = site.field("name")?;
                let name = index::qualify(pkg, ident.text());
                let f = self.resolved.get(&name)?;
                (f.def.file == file && f.def.span == ident.span()).then_some(Routine {
                    name,
                    site,
                    signature: &f.sig,
                    annotated: f.annotated,
                    minimum: f.minimum,
                })
            })
    }
}

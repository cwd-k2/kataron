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
    pub reports: &'a Reports,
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
    pub fn annotations(&self, file: &str) -> &index::Annotations {
        &self.batch.scopes[file].annotations
    }
    pub fn program(&self, file: &str) -> &Program<'a> {
        &self.batch.programs[file]
    }
    pub fn names(&self, file: &str, package: &str) -> Option<&Names> {
        self.batch.scopes.get(file)?.packages.get(package)
    }
    pub fn has_function(&self, name: &str) -> bool {
        self.resolved.contains_key(name)
    }

    /// Only an explicit hash layout supports structural validation. Native
    /// class fields and external interfaces have opaque representations.
    pub fn layout(&self, name: &str, args: &[crate::types::Ty]) -> Option<crate::types::Ty> {
        self.batch.scopes.values().find_map(|scope| {
            let names = scope.packages.get(name)?;
            if names.contains_key("#native") {
                return None;
            }
            let params = &names.get("#layout")?.params;
            let map = params.iter().cloned().zip(args.iter().cloned()).collect();
            Some(names.get("#fields")?.body.subst(&map))
        })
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

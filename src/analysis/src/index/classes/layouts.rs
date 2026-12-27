//! Private representation is workspace metadata. It is neither an exported
//! type alias nor a callable symbol. Native objects never expose hash storage.
use super::*;
use crate::types::{Bindings as Substitutions, Fields};
use std::collections::BTreeSet;

#[derive(Default)]
pub(crate) struct Layouts {
    declarations: BTreeMap<String, Layout>,
    native: BTreeSet<String>,
}

#[derive(PartialEq)]
pub(crate) struct Layout {
    owner: Definition,
    paired: bool,
    fields: Option<Ty>,
    hash_reader: Option<Ty>,
    site: Location,
}

impl Layout {
    pub fn specialize(&self, args: &[Ty]) -> Option<Ty> {
        self.fields.as_ref().map(|ty| self.substitute(ty, args))
    }

    pub fn read_value(&self, args: &[Ty]) -> Option<Ty> {
        if self.owner.params.len() != args.len() {
            return None;
        }
        self.hash_reader
            .as_ref()
            .map(|ty| self.substitute(ty, args))
    }

    fn substitute(&self, ty: &Ty, args: &[Ty]) -> Ty {
        let map: Substitutions = self
            .owner
            .params
            .iter()
            .cloned()
            .zip(args.iter().cloned())
            .collect();
        ty.subst(&map)
    }

    pub fn construct(&self, storage: &Ty) -> (Ty, Option<Ty>) {
        let mut map = Substitutions::new();
        if let Some(fields) = &self.fields {
            fields.bind(storage, &mut map);
        }
        (
            self.owner.body.subst(&map),
            self.fields.as_ref().map(|ty| ty.subst(&map)),
        )
    }
}

impl Layouts {
    pub(crate) fn changed(&self, next: &Self, name: &str) -> bool {
        self.is_native(name) != next.is_native(name)
            || self.declarations.get(name) != next.declarations.get(name)
    }
    pub fn is_native(&self, pkg: &str) -> bool {
        self.native.contains(pkg)
    }
    pub fn hash_layout(&self, pkg: &str) -> Option<&Layout> {
        if self.is_native(pkg) {
            return None;
        }
        self.declarations.get(pkg)
    }
    pub fn fields(&self, pkg: &str) -> Option<&Fields> {
        match self.declarations.get(pkg)?.fields.as_ref()? {
            Record(fields) => Some(fields),
            _ => None,
        }
    }

    pub fn collect(&mut self, path: &str, bound: &bindings::Bindings<'_>, out: &mut Report) {
        for &(pkg, n) in &bound.statements {
            if n.native_class() {
                self.native.insert(pkg.into());
            }
        }
        for &(pkg, n) in &bound.items {
            let Some((site, text, header)) =
                n.contracts().and_then(|c| c.terms.get(&n.span().start))
            else {
                continue;
            };
            if !is_contract(text) {
                continue;
            }
            let names = &bound.packages[pkg];
            let location = Location {
                file: path.into(),
                span: site.clone(),
            };
            let layout = match parse(pkg, text, header, names, location) {
                Ok(layout) => layout,
                Err(error) => {
                    out.emit(site.clone(), "InvalidType", error);
                    continue;
                }
            };
            let name = "__PACKAGE__";
            out.static_heads.insert(site.start, name.into());
            let start = site.start + text.find(name).unwrap();
            let span = start..start + name.len();
            out.symbols.push(crate::Symbol {
                name: pkg.into(),
                span: span.clone(),
                def: Location {
                    file: path.into(),
                    span,
                },
                ty: layout.owner.body.clone(),
                declaration: true,
            });
            self.register(pkg, layout, out);
        }
    }
    // A package may have one implementation and one interface, in either
    // load order. Omission of a public layout leaves the private one intact.
    fn register(&mut self, pkg: &str, layout: Layout, out: &mut Report) {
        let Some(current) = self.declarations.get_mut(pkg) else {
            self.declarations.insert(pkg.into(), layout);
            return;
        };
        let external = crate::source::is_interface(&layout.site.file);
        if current.paired || external == crate::source::is_interface(&current.site.file) {
            out.emit(
                layout.site.span,
                "InvalidType",
                format!(
                    "duplicate package contract for {pkg} (first in {})",
                    current.site.file
                ),
            );
            return;
        }
        let (public, private) = if external {
            (&layout, &*current)
        } else {
            (&*current, &layout)
        };
        let conflict = public.owner.params != private.owner.params
            || (public.hash_reader.is_some() && private.fields.is_some())
            || (public.fields.is_some() && public.fields != private.fields);
        if conflict {
            out.emit(
                layout.site.span.clone(),
                "InterfaceConflict",
                format!(
                    "incompatible package contract for {pkg} in {}",
                    current.site.file
                ),
            );
        }
        // Always retain the source layout. Only the interface may grant
        // public reads, and a conflict must revoke that grant in either order.
        let interface = if external {
            layout
        } else {
            std::mem::replace(current, layout)
        };
        current.paired = true;
        current.hash_reader = if conflict {
            None
        } else {
            interface.hash_reader
        };
    }
}

fn parse(
    pkg: &str,
    text: &str,
    header: &crate::syntax::Header,
    names: &Names,
    site: Location,
) -> Result<Layout, String> {
    let (name, params, tail) = contract::head(text[3..].trim(), header)?;
    if pkg == "main" || name != "__PACKAGE__" {
        return Err("expected a contract in a named package".into());
    }
    let tail = tail
        .strip_prefix(':')
        .and_then(|s| s.trim().strip_prefix("Type"))
        .ok_or("expected : Type")?
        .trim();
    let hash_reader = signature::contract::hash_reader(tail, names, &params)?;
    if hash_reader.is_some() && !crate::source::is_interface(&site.file) {
        return Err("a readonly hash index requires an interface".into());
    }
    let fields = if tail.is_empty() || hash_reader.is_some() {
        None
    } else {
        if !tail.starts_with('{') {
            return Err("expected fields in braces".into());
        }
        Some(signature::contract::value(
            &format!("+{tail}"),
            names,
            &params,
        )?)
    };
    Ok(Layout {
        owner: identity(pkg, params),
        paired: false,
        fields,
        hash_reader,
        site,
    })
}

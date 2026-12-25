//! Class identity is independent of the storage type. A blessed record
//! remains indexable, and an unblessed record never acquires methods by shape.
use super::*;
use crate::index::Instance;

impl Check<'_> {
    pub(in crate::check) fn instance(&self, site: Expr<'_>) -> Option<Instance> {
        let span = site.span();
        if let Some(class) = self.body.instances.get(&(span.start, span.end)) {
            return Some(class.clone());
        }
        match self
            .env
            .get(&self.program.binding(site))?
            .shape
            .as_deref()?
        {
            relations::Shape::Instance(class) => Some(class.clone()),
            _ => None,
        }
    }
    // A method returning its unchanged first parameter forwards the
    // receiver's class. Plain function calls never instantiate this fact.
    pub(in crate::check) fn return_instance(&self, site: Expr<'_>) -> Option<Instance> {
        if let Some(class) = self.instance(site) {
            return Some(class);
        }
        let slot = self.env.get(&self.program.binding(site))?;
        (site.kind() == "scalar" && self.body.invocant == Some(slot.def.start))
            .then_some(Instance::Invocant)
    }
    pub(super) fn remember_instance(&mut self, site: Expr<'_>, class: Instance) {
        let span = site.span();
        self.body.instances.insert((span.start, span.end), class);
    }
    pub(super) fn bless(&mut self, site: Expr<'_>, args: &[Expr<'_>]) {
        let class = match args.get(1) {
            None => Some(Instance::Fixed(self.pkg.clone())),
            Some(name) if name.text() == "__PACKAGE__" => Some(Instance::Fixed(self.pkg.clone())),
            Some(name)
                if (name.text() == "$_[0]" && self.body.first_shift.is_none()
                    || matches!(name.text(), "shift" | "shift()")
                        && self.body.first_shift == Some(name.span().start))
                    && self.body.open_arguments =>
            {
                Some(Instance::Invocant)
            }
            Some(name)
                if self
                    .env
                    .get(&self.program.binding(*name))
                    .is_some_and(|slot| {
                        self.body.invocant == Some(slot.def.start)
                            && !self.body.writes.contains(&slot.def.start)
                    }) =>
            {
                Some(Instance::Invocant)
            }
            Some(name) => crate::extension::literal(*name).map(|s| Instance::Fixed(s.into())),
        };
        if let Some(obj) = self.env.get(&self.program.binding(args[0])) {
            let origins = obj.origins.clone();
            for s in self
                .env
                .values_mut()
                .filter(|s| !s.origins.is_disjoint(&origins))
            {
                s.shape = class
                    .clone()
                    .map(|c| std::sync::Arc::new(relations::Shape::Instance(c)));
            }
        }
        if let Some(class) = class {
            self.remember_instance(site, class)
        }
    }
    pub(super) fn receiver(&self, site: Expr<'_>, ty: &Ty) -> Option<String> {
        if site.text() == "__PACKAGE__" {
            return Some(self.pkg.clone());
        }
        if site.kind() == "bareword" {
            return Some(site.text().into());
        }
        match self.instance(site) {
            Some(Instance::Fixed(class)) => Some(class),
            Some(Instance::Invocant) => Some(self.pkg.clone()),
            None => match ty {
                Named(name) => Some(name.clone()),
                _ if matches!(site.text(), "$self" | "$class") => Some(self.pkg.clone()),
                _ => None,
            },
        }
    }
}

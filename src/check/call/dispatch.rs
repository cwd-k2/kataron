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

        if site.kind() == "hash_element_expression" {
            return self.field_class(site);
        }
        if site.get("operator") == "//" || site.get("operator") == "||" {
            let right = self.instance(site.field("right")?)?;
            let left = site.field("left")?;
            if self.instance(left).as_ref() == Some(&right) || left.text() == "undef" {
                return Some(right);
            }
        }
        if self.body.arguments == Arguments::Original
            && site.kind() == "array_element_expression"
            && site.text().starts_with("$_[")
            && let Ok(i) = site.get("index").parse::<usize>()
            && let Some(name) = self.body.classes.get(i).filter(|s| !s.is_empty())
        {
            return Some(Instance::Fixed(name.clone()));
        }
        if self.body.open_arguments
            && self.body.loop_exits.is_empty()
            && self.body.arguments == Arguments::Shifted(span.start)
            && let Some(name) = self.body.classes.first().filter(|s| !s.is_empty())
        {
            return Some(Instance::Fixed(name.clone()));
        }
        if self.body.open_arguments
            && self.body.loop_exits.is_empty()
            && (self.body.arguments == Arguments::Shifted(span.start)
                || self.body.arguments == Arguments::Original && site.text() == "$_[0]")
        {
            return Some(Instance::Invocant);
        }
        if site.get("operator") == "||"
            && site
                .field("left")
                .and_then(Self::referent)
                .is_some_and(|v| v.text() == site.get("right"))
            && let Some(rhs) = site.field("right").filter(|v| v.kind() == "scalar")
        {
            return self.instance(rhs);
        }
        if site.kind() == "parenthesized_expression" && site.list().len() == 1 {
            return self.instance(site.first()?);
        }
        let slot = self.env.get(&self.program.binding(site))?;
        if site.kind() == "scalar"
            && !self.body.stores.contains(&slot.def.start)
            && let Some(i) = self.body.inputs.get(&slot.def.start)
            && let Some(name) = self.body.classes.get(*i).filter(|s| !s.is_empty())
        {
            return Some(Instance::Fixed(name.clone()));
        }
        if site.kind() == "scalar"
            && self.body.invocant == Some(slot.def.start)
            && !self.body.stores.contains(&slot.def.start)
            && matches!(
                slot.current,
                Unknown | Var(_) | Record(_) | Open(..) | Hash(_)
            )
        {
            return Some(Instance::Invocant);
        }
        match slot.shape.as_deref()? {
            relations::Shape::Instance(class) => Some(class.clone()),
            _ => None,
        }
    }
    pub(in crate::check) fn referent(site: Expr<'_>) -> Option<Expr<'_>> {
        if site.get("function") != "ref" {
            return None;
        }
        let arg = site.field("arguments").or_else(|| site.first())?;
        let args = arg.list();
        match args.as_slice() {
            [v] if v.kind() == "scalar" => Some(*v),
            _ => None,
        }
    }
    pub(in crate::check) fn remember_instance(&mut self, site: Expr<'_>, class: Instance) {
        let span = site.span();
        self.body.instances.insert((span.start, span.end), class);
    }
    pub(super) fn bless(&mut self, site: Expr<'_>, args: &[Expr<'_>]) {
        let class = match args.get(1) {
            None => Some(Instance::Fixed(self.pkg.clone())),
            Some(name) if name.text() == "__PACKAGE__" => Some(Instance::Fixed(self.pkg.clone())),
            Some(name) if self.instance(*name) == Some(Instance::Invocant) => {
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
    pub(in crate::check) fn receiver(&self, site: Expr<'_>, ty: &Ty) -> Option<String> {
        if let Some(value) = Self::referent(site)
            && self.lookup("ref").is_none()
        {
            return self.receiver(value, &Unknown);
        }
        if site.text() == "__PACKAGE__" {
            return Some(self.pkg.clone());
        }
        if let Some(name) =
            crate::extension::literal(site).filter(|s| index::hierarchy::class_name(s))
        {
            return Some(name.into());
        }
        if site.kind() == "bareword" {
            return Some(site.text().into());
        }
        if site.kind() == "scalar"
            && let Some(relations::Shape::Text(s)) = self
                .env
                .get(&self.program.binding(site))
                .and_then(|v| v.shape.as_deref())
            && index::hierarchy::class_name(s)
        {
            return Some(s.clone());
        }
        match self.instance(site) {
            Some(Instance::Fixed(class)) => Some(class),
            Some(Instance::Invocant) => Some(self.pkg.clone()),
            None => match ty {
                Named(name) => Some(name.clone()),
                Unknown
                    if matches!(site.text(), "$self" | "$class")
                        && !self
                            .env
                            .get(&self.program.binding(site))
                            .is_some_and(|s| self.body.stores.contains(&s.def.start)) =>
                {
                    Some(self.pkg.clone())
                }
                _ => None,
            },
        }
    }
}

/// Only these parts of a declaration depend on the receiver and call form.
pub(super) struct Member {
    pub sig: Sig,
    pub instance: Option<Instance>,
    pub mutates: BTreeSet<usize>,
}

impl Check<'_> {
    pub(super) fn specialize_member(
        &mut self,
        call: Call<'_, '_>,
        (receiver, storage): &(Expr<'_>, Ty),
        f: &Function,
        owner: Option<&str>,
    ) -> Member {
        use index::Accessor::*;
        let mut sig = f.sig.clone();
        let mut mutates = f.mutates.clone();
        let mut instance = f.instance.as_ref();
        match f.generated {
            None => (),
            Some(ReadOnlySetter) => {
                self.out.emit(
                    call.site.span(),
                    "TypeMismatch",
                    format!("{} is a read-only setter", call.name),
                );
                sig.effects = Some(Effects::label("Exn"));
            }
            Some(Constructor) => instance = Some(&Instance::Invocant),
            Some(_) if call.nodes.is_empty() => {
                if let Record(fields) | Open(fields, _) = storage
                    && let Some((ty, false)) = fields.get(call.name)
                {
                    sig.ret = ty.clone();
                }
            }
            Some(Fluent) if call.nodes.iter().all(|n| !lists::spread_node(*n)) => {
                instance = Some(&Instance::Invocant);
                sig.ret = self
                    .receiver(*receiver, storage)
                    .map_or_else(|| storage.clone(), Named);
                mutates.insert(0);
                sig.effects = Some(Effects::label("State"));
            }
            Some(Read) => (),
            Some(_) => {
                mutates.insert(0);
            }
        }
        let instance = match instance {
            Some(Instance::Invocant) => self
                .instance(*receiver)
                .or_else(|| owner.map(|s| Instance::Fixed(s.into()))),
            other => other.cloned(),
        };
        Member {
            sig,
            instance,
            mutates,
        }
    }
}

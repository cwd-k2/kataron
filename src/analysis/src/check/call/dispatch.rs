//! Class identity is independent of the storage type. A blessed record
//! remains indexable, and an unblessed record never acquires methods by shape.
use super::*;
use crate::index::Instance;

impl Check<'_> {
    // ref $_[0] ? ref shift : shift normalizes an instance or a
    // class name. Both the guard and the value must use the same input.
    pub(in crate::check) fn selected_class(
        &self,
        cond: Expr<'_>,
        yes: Expr<'_>,
    ) -> Option<Instance> {
        let test = self.program.instruction(cond);
        let arm = self.program.instruction(yes);
        if matches!(test.op, Op::Builtin("ref"))
            && matches!(arm.op, Op::Builtin("ref"))
            && let [v] = test.inputs.as_slice()
            && v.text() == "$_[0]"
            && let [arg] = arm.inputs.as_slice()
            && self.body.direct_input(*arg) == Some(0)
            && self.lookup("ref").is_none()
            && !self.imports.contains_key("ref")
        {
            return self.instance(*arg);
        }
        self.instance(yes)
    }
    // Nominal checks require dispatch evidence on the value itself.
    // The implicit first argument could be an unblessed class string.
    pub(in crate::check) fn has_dispatch_class(&self, site: Expr<'_>, expected: &str) -> bool {
        let span = site.span();
        let class = self
            .body
            .values
            .instances
            .get(&(span.start, span.end))
            .or_else(|| {
                let slot = self.env.get(&self.program.binding(site))?;
                match slot.shape.as_deref()? {
                    relations::Shape::Instance(class) => Some(class),
                    _ => None,
                }
            });
        match class {
            Some(Instance::Fixed(class)) => class == expected,
            Some(Instance::Invocant) => self.pkg == expected,
            None => false,
        }
    }

    pub(in crate::check) fn instance(&self, site: Expr<'_>) -> Option<Instance> {
        let span = site.span();
        if let Some(class) = self.body.values.instances.get(&(span.start, span.end)) {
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
        if let Some(i) = self.body.direct_input(site) {
            if let Some(name) = self.body.params.classes.get(i).filter(|s| !s.is_empty()) {
                return Some(Instance::Fixed(name.clone()));
            }
            if i == 0 && (self.body.definition.is_some() || self.body.callback.prefix == 0) {
                return Some(Instance::Invocant);
            }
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
            && !self.body.flow.stores.contains(&slot.def.start)
            && let Some(i) = self.body.params.positions.get(&slot.def.start)
            && let Some(name) = self.body.params.classes.get(*i).filter(|s| !s.is_empty())
        {
            return Some(Instance::Fixed(name.clone()));
        }
        if let Some(relations::Shape::Instance(class @ Instance::Fixed(_))) = slot.shape.as_deref()
        {
            return Some(class.clone());
        }
        if site.kind() == "scalar"
            && self.body.params.invocant == Some(slot.def.start)
            && !self.body.flow.stores.contains(&slot.def.start)
            // In a typed constructor the class string
            // is a dispatch receiver, but is not itself an instance.
            && (matches!(slot.current, Unknown | Var(_) | Record(_) | Open(..) | Hash(_))
                || slot.current == Str
                    && matches!(&self.body.result.expected, Some(Object(class)|Generic(class,_)) if class == &self.pkg))
        {
            return Some(Instance::Invocant);
        }
        if let Object(class) | Generic(class, _) = &slot.current {
            return Some(Instance::Fixed(class.clone()));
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
        self.body
            .values
            .instances
            .insert((span.start, span.end), class);
    }
    pub(in crate::check) fn dynamic_receiver(&self, site: Expr<'_>) -> bool {
        if self.body.native_method && matches!(site.text(), "__CLASS__" | "$self") {
            return true;
        }
        let value = Self::referent(site).unwrap_or(site);
        value.kind() == "scalar"
            && self
                .env
                .get(&self.program.binding(value))
                .is_some_and(|slot| {
                    self.body.params.invocant == Some(slot.def.start)
                        && !self.body.flow.stores.contains(&slot.def.start)
                })
    }
    pub(super) fn bless(&mut self, site: Expr<'_>, args: &[Expr<'_>]) {
        let class = match args.get(1) {
            None => Some(Instance::Fixed(self.pkg.clone())),
            Some(name) if name.text() == "__PACKAGE__" => Some(Instance::Fixed(self.pkg.clone())),
            Some(name)
                if self.dynamic_receiver(*name)
                    || self.instance(*name) == Some(Instance::Invocant) =>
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
    pub(super) fn class_literal(&self, site: Expr<'_>) -> Option<String> {
        if let Some(s) = crate::extension::literal(site).filter(|v| index::hierarchy::class_name(v))
        {
            return Some(s.into());
        }
        if !matches!(
            site.kind(),
            "bareword" | "ambiguous_function_call_expression" | "function_call_expression"
        ) || site.field("arguments").is_some()
        {
            return None;
        }
        let name = site.field("function").unwrap_or(site).text();
        if let Some(index::Accessor::ClassConstant(s)) = self.lookup(name)?.generated.as_ref() {
            return Some(s.clone());
        }
        None
    }
    pub(in crate::check) fn receiver(&self, site: Expr<'_>, ty: &Ty) -> Option<String> {
        if let Some(value) = Self::referent(site)
            && self.lookup("ref").is_none()
        {
            return self.receiver(value, &Unknown);
        }
        if matches!(site.text(), "__PACKAGE__" | "__CLASS__") {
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
                Object(name) | Generic(name, _) | Named(name) => Some(name.clone()),
                Unknown
                    if site.text() == "$self"
                        && !self
                            .env
                            .get(&self.program.binding(site))
                            .is_some_and(|s| self.body.flow.stores.contains(&s.def.start)) =>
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
        let mut sig = self.receiver_signature(f, storage, owner);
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
            Some(Constructor) => {
                instance = Some(&Instance::Invocant);
                if let Some(class) = owner {
                    sig.ret = Object(class.into());
                }
            }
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
                    .map_or_else(|| storage.clone(), Object);
                mutates.insert(0);
                sig.effects = Some(Effects::label("State"));
            }
            Some(Read) => (),
            Some(_) => {
                mutates.insert(0);
            }
        }
        let instance = match instance {
            Some(Instance::Invocant) if self.dynamic_receiver(*receiver) => {
                Some(Instance::Invocant)
            }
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

impl Check<'_> {
    fn receiver_signature(&self, f: &Function, storage: &Ty, owner: Option<&str>) -> Sig {
        let mut sig = f.sig.clone();
        if let Some(owner) = owner {
            if f.instance == Some(Instance::Invocant) {
                match &mut sig.ret {
                    Object(name) | Generic(name, _) => *name = owner.into(),
                    _ => {}
                }
            }
            if let Some(recv) = sig.args.first_mut()
                && let Some(base) = recv.class_name()
                && self.hierarchy.lineage(owner).any(|name| name == base)
                && owner != base
            {
                *recv = storage.clone();
            }
        }
        sig
    }

    // Resolve every branch before publishing any result or effect. A
    // precondition, mutation or unbound parameter requires a narrower call.
    pub(in crate::check) fn union_readers(
        &self,
        receiver: &Ty,
        name: &str,
    ) -> Option<Vec<(Ty, Sig)>> {
        let Union(arms) = receiver else { return None };
        arms.iter()
            .map(|arm| {
                let owner = arm.class_name()?;
                let method = self.hierarchy.resolve(&self.idx, owner, name)?;
                if !method.annotated
                    || method.minimum > 1
                    || !method.sig.requires.is_empty()
                    || !method.mutates.is_empty()
                    || !matches!(
                        method.generated,
                        None | Some(index::Accessor::Property | index::Accessor::Read)
                    )
                {
                    return None;
                }
                let sig = self.receiver_signature(method, arm, Some(owner));
                let input = sig.args.first()?;
                if input.class_name() != Some(owner) {
                    return None;
                }
                let mut bindings = Bindings::new();
                input.bind(arm, &mut bindings);
                if sig
                    .vars
                    .iter()
                    .any(|v| !bindings.contains_key(v) && sig.ret.mentions(v))
                {
                    return None;
                }
                let specialized = sig.subst(&bindings);
                if specialized.args[0].accepts(arm) != Verdict::Ok || specialized.ret == Unknown {
                    return None;
                }
                Some((arm.clone(), specialized))
            })
            .collect()
    }
}

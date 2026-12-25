//! Read-only interface facts. External routines and generated methods have
//! no assumed purity. An object result describes dispatch, independently
//! of the concrete storage hidden by the implementation.
use super::*;
use index::Instance;
mod catalog;
pub(super) use catalog::Contract;
use catalog::{API, Outcome};

pub(in crate::check) fn imports<'a>(module: &str, name: &'a str) -> Vec<&'a str> {
    if let Some(group) = API.tags.get(module).and_then(|d| d.get(name)) {
        return group.iter().map(String::as_str).collect();
    }
    vec![name]
}
pub(super) fn builtin(name: &str) -> Option<&'static Contract> {
    API.builtins.get(name)
}
fn role(class: &str) -> Option<&'static str> {
    let (group, path) = class.split_once("::")?;
    let (_, leaf) = path.rsplit_once("::")?;
    API.roles
        .get(&format!("{group}::*::{leaf}"))
        .map(String::as_str)
}
pub(super) fn function(key: &str) -> Option<&'static Contract> {
    let (package, name) = key.rsplit_once("::")?;
    API.functions.get(package)?.get(name)
}
impl Check<'_> {
    pub(in crate::check) fn import_instance(&mut self, stmt: Expr<'_>) {
        if let Some(class) = API.injects.get(stmt.get("module"))
            && let Some(arg) = stmt.children().get(1)
            && let Some(var) = arg
                .list()
                .first()
                .and_then(|n| n.first())
                .filter(|v| v.kind() == "scalar")
            && let Some(slot) = self.env.get_mut(&self.program.binding(var))
        {
            slot.shape = Some(std::sync::Arc::new(relations::Shape::Instance(
                Instance::Fixed(class.clone()),
            )));
            slot.current = Object(class.clone());
        }
    }
    // HashBase constants preserve the exact key (including case and
    // leading underscores). Never lowercase arbitrary Perl expressions.
    pub(in crate::check) fn field_key<'s>(&'s self, key: Expr<'s>) -> Option<&'s str> {
        if let Some(literal) = crate::extension::literal(key) {
            return Some(literal);
        }
        let name = key.text().strip_prefix('+')?.trim();
        if !crate::rules::identifier(name) {
            return None;
        }
        match self.lookup(name)?.generated.as_ref()? {
            index::Accessor::FieldKey(s) => Some(s),
            _ => None,
        }
    }
    pub(in crate::check) fn field_class(&self, site: Expr<'_>) -> Option<Instance> {
        let base = site.first()?;
        let key = self.field_key(site.field("key")?)?;
        let class = if base.kind() != "container_variable" {
            let owner = self.receiver(base, &Unknown)?;
            self.hierarchy
                .lineage(&owner)
                .find_map(|c| API.fields.get(c)?.get(key))
                .or_else(|| API.fields.get(role(&owner)?)?.get(key))?
        } else {
            let slot = self.env.get(&self.element_binding(site, base))?;
            if !self.body.named_inputs.contains(&slot.def.start)
                || self.body.writes.contains(&slot.def.start)
            {
                return None;
            }
            API.named
                .get(&qualify(&self.pkg, &self.body.routine))?
                .get(key)?
        };
        Some(Instance::Fixed(class.clone()))
    }
    // These are positional conventions of library callbacks. Do not
    // associate a class with the spelling of a user's lexical variable.
    pub(in crate::check) fn input_classes(&self, name: &str) -> &'static [String] {
        self.hierarchy
            .lineage(&self.pkg)
            .find_map(|class| API.parameters.get(class)?.get(name))
            .map_or(&[], Vec::as_slice)
    }
    pub(in crate::check) fn known_function(&self, name: &str) -> bool {
        builtin(name).is_some()
            || self.imports.get(name).map_or_else(
                || function(&qualify(&self.pkg, name)).is_some(),
                |k| function(k).is_some(),
            )
    }
    pub(super) fn api_method(&self, class: &str, method: &str) -> Option<&'static Contract> {
        let parent = method.strip_prefix("SUPER::");
        self.hierarchy
            .lineage(class)
            .skip(usize::from(parent.is_some()))
            .find_map(|pkg| API.methods.get(pkg)?.get(parent.unwrap_or(method)))
            .or_else(|| API.methods.get(role(class)?)?.get(parent.unwrap_or(method)))
    }
    pub(super) fn interface_result(
        &mut self,
        site: Expr<'_>,
        spec: &Contract,
        params: &[(Expr<'_>, Ty)],
        dispatch: Option<&str>,
        has_signature: bool,
        spread: bool,
    ) -> Option<Ty> {
        if !has_signature
            && let Some(min) = spec.minimum
            && !spec.accepts_count(params.len())
        {
            if spread {
                return None;
            }
            self.out.emit(
                site.span(),
                "ArityMismatch",
                format!("expected at least {min} arguments, got {}", params.len()),
            );
        }
        let receiver = site.field("invocant");
        let class = match &spec.result {
            Outcome::Invocant => receiver
                .and_then(|v| self.instance(v))
                .or_else(|| dispatch.map(|s| Instance::Fixed(s.to_owned()))),
            Outcome::Instance(class) => Some(Instance::Fixed(class.clone())),
            _ => None,
        };
        if let Some(target) = class
            && !self
                .body
                .instances
                .contains_key(&(site.span().start, site.span().end))
        {
            self.remember_instance(site, target);
        }
        // Keep dispatch metadata even when the source signature supplies
        // the value type and the effect row.
        if has_signature {
            return None;
        }
        self.body.uncertain = true;
        if spec.throws() {
            self.observe(site, "throw", &Effects::label("Exn"));
            return Some(Never);
        }
        Some(spec.value(dispatch, params.len(), params.first().map(|p| p.1.clone())))
    }
}

impl Contract {
    pub(super) fn class(&self, owner: &str) -> Option<String> {
        match &self.result {
            Outcome::Invocant => Some(owner.into()),
            Outcome::Instance(class) => Some(class.clone()),
            _ => None,
        }
    }
    pub(super) fn value(&self, owner: Option<&str>, count: usize, first: Option<Ty>) -> Ty {
        match &self.result {
            Outcome::Value(t) => t.clone(),
            Outcome::Instance(cls) => Object(cls.clone()),
            Outcome::Invocant => owner.map_or(Unknown, |s| Object(s.to_owned())),
            Outcome::Header if count == 0 => Str.nullable(),
            Outcome::CheckedInstance => first.map_or(Unknown, Ty::nullable),
            _ => Unknown,
        }
    }
}

impl Check<'_> {
    pub(in crate::check) fn class_guard(&mut self, cond: Expr<'_>) {
        let name = cond.get("function");
        let Some(key) = self
            .imports
            .get(name)
            .map(String::as_str)
            .or_else(|| name.contains("::").then_some(name))
        else {
            return;
        };
        if let Some(class) = API.refines.get(key)
            && !self.idx.get(key).is_some_and(|f| f.annotated)
            && let Some(arg) = cond.field("arguments").filter(|n| n.kind() == "scalar")
            && let Some(slot) = self.env.get_mut(&self.program.binding(arg))
        {
            slot.shape = Some(std::sync::Arc::new(relations::Shape::Instance(
                Instance::Fixed(class.clone()),
            )));
        }
    }

    // A declared postcondition can remove undef only on its specified
    // domain. It neither manufactures a result nor affects overrides.
    pub(super) fn apply_postconditions(
        &mut self,
        site: Expr<'_>,
        class: &str,
        name: &str,
        args: &[(Expr<'_>, Ty)],
        ret: &mut Ty,
    ) {
        let key = qualify(class, name);
        if let Some(required) = API.required.get(&key) {
            for &i in required {
                if args.get(i).is_none_or(|(_, t)| *t == Undef) {
                    self.out.emit(
                        site.span(),
                        "TypeMismatch",
                        format!("{name} requires defined argument {i}"),
                    );
                }
            }
        }
        let Some(rule) = API.non_null.get(&key) else {
            return;
        };
        let Some((arg, actual)) = args.get(rule.input) else {
            return;
        };
        if *actual == Undef {
            return;
        }
        if let Some(expected) = &rule.class
            && self.instance(*arg).is_none_or(|inst| match inst {
                Instance::Fixed(pkg) => pkg != *expected,
                Instance::Invocant => self.pkg != *expected,
            })
        {
            return;
        }
        if let Some(producer) = &rule.producer {
            let Some(owner) = arg
                .field("invocant")
                .and_then(|v| self.receiver(v, &Unknown))
            else {
                return;
            };
            if qualify(&owner, arg.get("method")) != *producer
                || arg.field("arguments").is_some_and(|a| !a.list().is_empty())
                || self.idx.get(producer).is_some_and(|f| f.annotated)
            {
                return;
            }
        }
        if matches!(ret,Union(arms) if arms.contains(&Undef)) {
            *ret = ret.defined();
        }
    }
}

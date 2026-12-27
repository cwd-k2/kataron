//! Read-only interface facts. External routines and generated methods have
//! no assumed purity. An object result describes dispatch, independently
//! of the concrete storage hidden by the implementation.
use super::*;
use crate::stdlib::dispatch::DISPATCH;
use index::Instance;
mod callbacks;
use crate::stdlib::catalog;
mod fields;
pub(super) use catalog::Contract;
use catalog::Outcome;
impl Check<'_> {
    pub(in crate::check) fn import_instance(&mut self, stmt: Expr<'_>) {
        if let Some(class) = self.catalog.injection(stmt.get("module"))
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
    // These are positional conventions of library callbacks. Do not
    // associate a class with the spelling of a user's lexical variable.
    pub(in crate::check) fn input_classes(&self, name: &str) -> &'static [String] {
        self.lineage(&self.pkg)
            .find_map(|class| self.catalog.parameters(class, name))
            .map_or(&[], Vec::as_slice)
    }
    pub(in crate::check) fn known_function(&self, name: &str) -> bool {
        crate::stdlib::candidate(name).is_some()
            || crate::stdlib::module(self.imports.get(name).map_or(name, String::as_str)).is_some()
            || self.imports.get(name).map_or_else(
                || self.catalog.function(&qualify(&self.pkg, name)).is_some(),
                |k| self.catalog.function(k).is_some(),
            )
    }
    pub(super) fn api_method(&self, class: &str, method: &str) -> Option<&'static Contract> {
        let parent = DISPATCH.parent_method(method);
        self.lineage(class)
            .skip(usize::from(parent.is_some()))
            .find_map(|pkg| self.catalog.method(pkg, parent.unwrap_or(method)))
            .or_else(|| {
                self.catalog
                    .method(self.catalog.role(class)?, parent.unwrap_or(method))
            })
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
                .values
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
        self.unknown_effect();
        if let Outcome::Raise(row) = &spec.result {
            self.observe(site, "throw", row);
            return Some(Never);
        }
        Some(spec.value(dispatch, params.len(), |i| {
            params.get(i).map(|p| p.1.clone())
        }))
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
        if let Some(class) = self.catalog.refinement(key)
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
        if let Some(required) = self.catalog.required(&key) {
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
        let Some(rule) = self.catalog.postcondition(&key) else {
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

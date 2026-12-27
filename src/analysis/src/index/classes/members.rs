//! Merge successful provider projections with source attributes.
//! Preserve the provider's constructor inputs when a conversion is involved.
use super::attributes::{field, literal_attr};
use super::*;
use crate::stdlib::dispatch::DISPATCH;
use crate::types::Fields;
use std::collections::BTreeSet;
#[derive(Default)]
pub(in crate::index) struct Projection<'a> {
    pub attributes: BTreeMap<usize, Attribute<'a>>,
    // A hook can mutate the object even without a named receiver.
    pub hooks: BTreeMap<usize, Hook<'a>>,
}

pub(in crate::index) struct Members<'a> {
    pub path: &'a str,
    pub packages: &'a BTreeMap<String, Names>,
    pub layouts: &'a Layouts,
    pub annotations: &'a Annotations,
}
impl Members<'_> {
    pub(in crate::index) fn project<'s>(
        &self,
        statements: &[(&str, Expr<'s>)],
        idx: &mut Index,
        out: &mut Report,
        projected: &mut BTreeSet<usize>,
        compositions: &mut BTreeSet<usize>,
    ) -> Projection<'s> {
        let mut result = Projection::default();
        let Projection { attributes, hooks } = &mut result;
        let Self {
            path,
            packages,
            layouts,
            annotations,
        } = *self;
        let mut constructors = BTreeMap::<&str, Fields>::new();
        let mut frameworks = BTreeMap::new();
        let mut custom = BTreeSet::new();
        for &(pkg, n) in statements {
            if n.native_class() {
                constructors.entry(pkg).or_default();
            }
            if n.kind() == "use_statement"
                && let Some(model) = providers::PROVIDERS.attributes.get(n.get("module"))
            {
                frameworks.insert(pkg, model);
            }
            if n.kind() == "subroutine_declaration_statement"
                && let Some(model) = frameworks.get(pkg)
            {
                if n.get("name") == model.argument_builder {
                    custom.insert(pkg);
                }
                if n.get("name") == model.initializer {
                    hooks.insert(
                        n.id(),
                        Hook {
                            receiver: crate::index::infer::receiver(n),
                            role: model.role,
                        },
                    );
                }
            }
            if n.kind() != "expression_statement" {
                continue;
            }
            let Some(call) = n.first() else { continue };
            if frameworks.contains_key(pkg) && finalizes_class(call) {
                projected.insert(call.span().start);
                continue;
            }
            let names = &packages[pkg];
            if !names.contains_key("__PACKAGE__") {
                continue;
            };
            let at = call.span().start;
            let attr = if layouts.is_native(pkg) {
                field(call, annotations)
            } else if let Some(model) = frameworks.get(pkg) {
                let name = call.get("function");
                if name == model.compose
                    || model.role && name == model.require
                    || model.modifiers.contains_key(name)
                {
                    if name == model.compose {
                        constructors.entry(pkg).or_default();
                    }
                    compositions.insert(at);
                    projected.insert(at);
                    continue;
                }
                if name == model.parent
                    && call
                        .field("arguments")
                        .and_then(hierarchy::parents)
                        .is_some()
                {
                    projected.insert(at);
                    continue;
                }
                if call.get("function") != model.declaration {
                    continue;
                }
                literal_attr(call, names, model)
            } else {
                continue;
            };
            let Some(mut a) = attr else { continue };
            if !a.resolve_type(layouts, pkg, call, out) {
                continue;
            }
            // Check agreement even if an explicit rule installed the accessor.
            if !projected.insert(at) {
                continue;
            }
            attributes.insert(at, a);
        }
        let present = initialization::analyze(statements, attributes, layouts, hooks);
        for &(pkg, stmt) in statements {
            let Some(call) = stmt.first() else { continue };
            let Some(a) = attributes.get_mut(&call.span().start) else {
                continue;
            };
            let class = &packages[pkg]["__PACKAGE__"];
            a.verify_presence(pkg, call, present[pkg].contains(a.name()), layouts, out);
            a.install(
                path,
                call.span(),
                pkg,
                class,
                idx,
                constructors.entry(pkg).or_default(),
            );
        }
        self.install_constructors(idx, constructors, custom);
        result
    }
    fn install_constructors(
        &self,
        idx: &mut Index,
        constructors: BTreeMap<&str, Fields>,
        custom: BTreeSet<&str>,
    ) {
        let Self { path, packages, .. } = *self;
        for (pkg, fields) in constructors {
            if custom.contains(pkg) {
                continue;
            }
            let Some(class) = packages[pkg].get("__PACKAGE__") else {
                continue;
            };
            let binding = idx
                .entry(
                    crate::index::MemberKey::Named(&format!("{pkg}::{}", DISPATCH.constructor))
                        .key(),
                )
                .or_insert_with(|| {
                    let mut f = objects::binding(path, 0..0);
                    f.generated = Some(Accessor::Constructor);
                    f.sig.args = vec![Record(Fields::new())];
                    f.sig.ret = class.body.clone();
                    f
                });
            if binding.generated == Some(Accessor::Constructor)
                && let Some(Record(inputs)) = binding.sig.args.first_mut()
            {
                binding.sig.vars = class.params.clone();
                for (name, ty) in fields {
                    inputs.entry(name).or_insert(ty);
                }
            }
        }
    }
}
fn finalizes_class(call: Expr<'_>) -> bool {
    call.get("method") == "make_immutable"
        && call.field("invocant").is_some_and(|meta| {
            meta.get("method") == "meta"
                && meta.get("invocant") == "__PACKAGE__"
                && meta.field("arguments").is_none()
        })
        && call.field("arguments").is_none()
}

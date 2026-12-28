//! Evaluate each operand once. A location can be an output, a reference
//! whose aliases acquire a class, or an ordinary argument. Only publish
//! writes and branch facts after all operands have returned.
use super::*;
use crate::stdlib::{Builtin, Output};

impl Check<'_> {
    pub(super) fn evaluate_locations(
        &mut self,
        site: Expr<'_>,
        spec: &Builtin<'static>,
        args: &[Expr<'_>],
        list: bool,
    ) -> Option<Ty> {
        let roles = &spec.plan.inputs;
        let mut pending = vec![];
        let mut value = spec.sig.ret.clone();
        let mut class = None;
        for (i, &arg) in args.iter().enumerate() {
            if roles.bare == Some(i) && arg.kind() == "bareword" {
                continue;
            }
            let output = roles.outputs.get(&i);
            let ty = if output.is_some()
                && matches!(
                    arg.kind(),
                    "hash_element_expression" | "array_element_expression"
                ) {
                self.element(arg, true)
            } else if roles.reference == Some(i)
                && arg.kind() == "autoquoted_bareword"
                && arg.text().starts_with(r"\%")
            {
                self.env
                    .get(&Binding::Named(arg.text()[1..].into()))
                    .map_or(Hash(Box::new(Unknown)), |s| s.current.clone())
            } else if list {
                self.list_value(arg)
            } else {
                self.scalar(arg)
            };
            if ty == Never {
                return None;
            }
            if let Some(out) = output {
                pending.push((arg, ty, out));
            } else if roles.reference == Some(i) {
                if matches!(ty, Str | Num | Int | Bool | Undef) {
                    self.out.emit(
                        arg.span(),
                        "TypeMismatch",
                        format!("{} needs a reference", spec.name),
                    );
                }
                value = ty;
            } else if roles.class == Some(i) {
                class = self.class_source(Some(&arg));
            } else if let Some(want) = spec.sig.args.get(i)
                && !matches!(want, Unknown | Any)
                && !self.numeric_text(arg)
                && ty != Unknown
            {
                self.expect(arg, want, &ty, &format!("{} argument {}", spec.name, i + 1));
            }
        }
        for (arg, old, out) in pending {
            self.publish_output(site, arg, old, out);
        }
        if let Some(i) = roles.tag {
            if roles.class.is_some_and(|index| index >= args.len()) {
                class = self.class_source(None);
            }
            self.tag_reference(site, args[i], class);
        }
        if let Some(i) = roles.instance {
            value = self.project_instance(site, args[i], value);
        }
        Some(value)
    }

    fn publish_output(&mut self, site: Expr<'_>, arg: Expr<'_>, old: Ty, out: &Output) {
        let dest = arg.field("variable").unwrap_or(arg);
        let ty = &out.ty;
        match dest.kind() {
            "scalar" => {
                let key = self.program.binding(dest);
                let mutation = if out.possible {
                    Mutation::Possible(ty.clone())
                } else {
                    if arg.kind() == "variable_declaration" {
                        self.infer_declaration(dest, ty)
                    }
                    Mutation::Replace(ty.clone())
                };
                self.mutate_slot(dest, key.clone(), mutation, "output destination");
                if out.defined_on_true {
                    self.body
                        .tests
                        .initialized
                        .entry(site.id())
                        .or_default()
                        .push(key);
                }
            }
            "hash_element_expression" | "array_element_expression" => {
                if !matches!(old, Unknown | Undef) && self.contracted_container(dest) {
                    self.check_arg(dest, &old, ty, "output destination");
                }
                let next = if out.possible {
                    old.join(ty.clone())
                } else {
                    ty.clone()
                };
                self.store_element(dest, &next);
            }
            _ => self.escaped(dest, false),
        }
    }
}

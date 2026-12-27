//! Evaluate operands left to right. Publish destinations only after the
//! final operand returns. Retain bindings for the successful branch.
use super::*;

impl Check<'_> {
    pub(super) fn open_handle(
        &mut self,
        site: Expr<'_>,
        count: usize,
        handle: &str,
        args: &[Expr<'_>],
    ) -> Option<()> {
        let ty = Named(handle.into()).nullable();
        let mut pending = vec![];
        for (i, &arg) in args.iter().enumerate() {
            if i >= count {
                if self.list_value(arg) == Never {
                    return None;
                }
                continue;
            }
            let dest = arg.field("variable").unwrap_or(arg);
            let old = if matches!(
                arg.kind(),
                "hash_element_expression" | "array_element_expression"
            ) {
                self.element(arg, true)
            } else {
                self.list_value(arg)
            };
            if old == Never {
                return None;
            }
            pending.push((dest, old, arg.kind() == "variable_declaration"));
        }
        for (dest, old, declared) in pending {
            match dest.kind() {
                "scalar" => {
                    let key = self.program.binding(dest);
                    if declared {
                        self.infer_declaration(dest, &ty);
                    }
                    self.mutate_slot(
                        dest,
                        key.clone(),
                        Mutation::Replace(ty.clone()),
                        "handle destination",
                    );
                    self.body
                        .tests
                        .initialized
                        .entry(site.id())
                        .or_default()
                        .push(key);
                }
                "hash_element_expression" | "array_element_expression" => {
                    if !matches!(old, Unknown | Undef) && self.contracted_container(dest) {
                        self.check_arg(dest, &old, &ty, "handle destination");
                    }
                    self.store_element(dest, &ty);
                }
                _ => self.escaped(dest, false),
            }
        }
        Some(())
    }

    pub(super) fn read_buffer(
        &mut self,
        dest: usize,
        params: &[Ty],
        args: &[Expr<'_>],
    ) -> Option<()> {
        let mut pending = None;
        for (i, &arg) in args.iter().enumerate() {
            if i == 0 && arg.kind() == "bareword" {
                continue;
            }
            let ty = self.scalar(arg);
            if ty == Never {
                return None;
            }
            if i == dest {
                pending = Some((arg.field("variable").unwrap_or(arg), ty));
            } else if let Some(want) = params.get(i)
                && !matches!(want, Unknown | Any)
                && !self.numeric_text(arg)
                && ty != Unknown
            {
                self.expect(arg, want, &ty, "read size or offset");
            }
        }
        if let Some((var, ty)) = pending {
            match var.kind() {
                "scalar" => self.edit_string(var, self.program.binding(var)),
                "hash_element_expression" | "array_element_expression" => {
                    self.check_arg(var, &ty, &Str, "read destination");
                    self.store_element(var, &ty.join(Str));
                }
                _ => self.escaped(var, false),
            }
        }
        Some(())
    }
}

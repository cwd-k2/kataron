//! Storage operations for streams and mutable buffers.
use super::*;

impl Check<'_> {
    pub(super) fn open_handle(&mut self, count: usize, handle: &str, args: &[Expr<'_>]) {
        for (i, &arg) in args.iter().enumerate() {
            if i < count {
                if arg.kind() == "variable_declaration"
                    && let Some(var) = arg.field("variable").filter(|v| v.kind() == "scalar")
                {
                    let annotation = self.annotation(var);
                    let ty = Named(handle.into()).nullable();
                    if let Some(bound) = &annotation {
                        self.check_arg(var, bound, &ty, "handle destination");
                    }
                    self.define(var, annotation, ty);
                    continue;
                }
                if matches!(
                    arg.kind(),
                    "hash_element_expression" | "array_element_expression"
                ) {
                    let target = self.element(arg, true);
                    let ty = Named(handle.into()).nullable();
                    if !matches!(target, Unknown | Undef | Never) {
                        self.check_arg(arg, &target, &ty, "handle destination");
                    }
                    self.store_element(arg, &ty);
                } else {
                    self.list_value(arg);
                    self.escaped(arg, false);
                }
            } else {
                self.list_value(arg);
            }
        }
    }

    // The byte count can be zero at EOF or undefined on failure. Reading
    // invalidates prior content facts even if the caller ignores the count.

    pub(super) fn read_buffer(&mut self, dest: usize, params: &[Ty], args: &[Expr<'_>]) {
        for (i, &arg) in args.iter().enumerate() {
            if i == 0 && arg.kind() == "bareword" {
                continue;
            }
            let ty = self.scalar(arg);
            if i == dest {
                let var = arg.field("variable").unwrap_or(arg);
                if var.kind() == "scalar" {
                    self.edit_string(var, self.program.binding(var));
                } else if matches!(
                    var.kind(),
                    "hash_element_expression" | "array_element_expression"
                ) {
                    self.check_arg(var, &ty, &Str, "read destination");
                    self.store_element(var, &ty.join(Str));
                } else {
                    self.escaped(var, false);
                }
            } else if let Some(want) = params.get(i)
                && !matches!(want, Unknown | Any)
                && !self.numeric_text(arg)
                && ty != Unknown
            {
                self.expect(arg, want, &ty, "read size or offset");
            }
        }
    }
}

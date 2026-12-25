//! Perl file and stream operations. The result of a file test is distinct
//! from evidence that a cached stat tuple is available on a successful edge.
use super::*;
impl Check<'_> {
    pub(super) fn io_call(&mut self, site: Expr<'_>, name: &str, args: &[Expr<'_>]) -> Option<Ty> {
        let result = match name {
            "open" | "sysopen" | "opendir" | "close" | "closedir" | "binmode" | "seek"
            | "truncate" | "mkdir" | "rmdir" | "chdir" | "rename" | "link" | "symlink"
            | "flock" | "eof" => Bool,
            "system" => Int,
            "printf" => Bool,
            "fileno" => Int.nullable(),
            "tell" => Int, // -1 on error
            "unlink" | "chmod" | "chown" | "utime" => Int,
            "readlink" => Str.nullable(),
            "readline" => builtins::contexts(Str.nullable(), Str.array()),
            _ if name.len() == 2
                && name.starts_with('-')
                && "rwxoRWXOezsfdlpSbctugkTBMAC".contains(&name[1..]) =>
            {
                if !args.first().is_some_and(|x| x.text() == "_") {
                    self.body.facts.stat_cache = false;
                }
                let ty = match name {
                    "-s" => Int,
                    "-M" | "-A" | "-C" => Num,
                    _ => Bool,
                };
                // Only _ reuses a proven stat. A second OS lookup can fail.
                if self.body.facts.stat_cache {
                    ty
                } else {
                    ty.nullable()
                }
            }
            _ => return None,
        };
        let opens = matches!(name, "open" | "sysopen" | "opendir");
        for (i, &arg) in args.iter().enumerate() {
            if opens && i == 0 {
                if arg.kind() == "variable_declaration"
                    && let Some(var) = arg.field("variable").filter(|v| v.kind() == "scalar")
                {
                    let handle = if name == "opendir" {
                        "DirHandle"
                    } else {
                        "IO::Handle"
                    };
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
                    let ty = Named(
                        if name == "opendir" {
                            "DirHandle"
                        } else {
                            "IO::Handle"
                        }
                        .into(),
                    )
                    .nullable();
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
        self.observe(site, name, &Effects::label("IO"));
        Some(result)
    }
}

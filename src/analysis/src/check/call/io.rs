//! Perl file and stream operations. The result of a file test is distinct
//! from evidence that a cached stat tuple is available on a successful edge.
use super::*;
pub(super) fn file_test(name: &str) -> bool {
    name.len() == 2 && name.starts_with('-') && "rwxoRWXOezsfdlpSbctugkTBMAC".contains(&name[1..])
}

impl Check<'_> {
    pub(super) fn io_call(&mut self, site: Expr<'_>, name: &str, args: &[Expr<'_>]) -> Option<Ty> {
        if matches!(name, "read" | "sysread") {
            return Some(self.read_buffer(site, name, args));
        }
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
            "stat" | "lstat" => return Some(self.stat_call(site, name, args)),
            _ if file_test(name) => return Some(self.stat_call(site, name, args)),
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

    // A bare _ is Perl's stat cache only in this operand position.
    // A fresh pathname lookup may fail even immediately after a success.
    fn stat_call(&mut self, site: Expr<'_>, name: &str, args: &[Expr<'_>]) -> Ty {
        let reuse = matches!(args, [arg] if arg.kind() == "bareword" && arg.text() == "_");
        let mut pathname = false;
        if !reuse {
            for &arg in args {
                let value = self.scalar(arg);
                pathname = value == Str;
                if file_test(name) && name != "-t" {
                    self.text_operand(arg, &value, index::TextUse::FileTest);
                }
            }
        }
        let cacheable = !matches!(name, "-t" | "-T" | "-B" | "-l" | "lstat");
        let cached = cacheable && reuse && self.body.flow.facts.stat_cache;
        self.body.flow.facts.stat_cache = cached;
        if cacheable && (reuse || pathname) {
            self.body.tests.stat_tests.insert(site.id());
        }
        self.observe(site, name, &Effects::label("IO"));
        let ty = match name {
            "stat" | "lstat" => {
                return builtins::contexts(
                    Bool,
                    Tuple(vec![if cached { Int } else { Int.nullable() }; 13]),
                );
            }
            "-s" => Int,
            "-M" | "-A" | "-C" => Num,
            _ => Bool,
        };
        if cached { ty } else { ty.nullable() }
    }

    // The byte count can be zero at EOF or undefined on failure. Reading
    // invalidates prior content facts even if the caller ignores the count.
    fn read_buffer(&mut self, site: Expr<'_>, name: &str, args: &[Expr<'_>]) -> Ty {
        if !(3..=4).contains(&args.len()) {
            self.out.emit(
                site.span(),
                "ArityMismatch",
                format!("{name} expects 3..4 arguments, got {}", args.len()),
            );
        }
        for (i, &arg) in args.iter().enumerate() {
            if i == 0 && arg.kind() == "bareword" {
                continue;
            }
            let ty = self.scalar(arg);
            if i == 1 {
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
            } else if i >= 2 && !self.numeric_text(arg) && ty != Unknown {
                self.expect(arg, &Num, &ty, "read size or offset");
            }
        }
        self.observe(site, name, &Effects::label("IO"));
        Int.nullable()
    }
}

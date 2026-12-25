//! Perl file and stream operations. The result of a file test is distinct
//! from evidence that a cached stat tuple is available on a successful edge.
use super::*;
impl Check<'_> {
    pub(super) fn io_call(&mut self, site: Expr<'_>, name: &str, args: &[Expr<'_>]) -> Option<Ty> {
        let result = match name {
            "open" | "sysopen" | "opendir" | "close" | "closedir" | "binmode" | "seek"
            | "truncate" | "mkdir" | "rmdir" | "chdir" | "rename" | "link" | "symlink"
            | "flock" | "eof" => Bool,
            "fileno" => Int.nullable(),
            "tell" => Int, // -1 on error
            "unlink" | "chmod" | "chown" | "utime" => Int,
            "readlink" => Str.nullable(),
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
        for &arg in args {
            self.list_value(arg);
        }
        if matches!(name, "open" | "sysopen" | "opendir") {
            if let Some(first) = args.first() {
                self.escaped(first.field("variable").unwrap_or(*first), false);
            }
        }
        self.observe(site, name, &Effects::label("IO"));
        Some(result)
    }
}

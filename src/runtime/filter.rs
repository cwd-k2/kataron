//! Adapter for the unread portion of a Perl compilation unit. Perl owns
//! module loading and phase order. The checker reads providers as data only.
use crate::{Document, Workspace, rules::identifier};
use std::{collections::BTreeSet, fs, path::Path};

fn qualified(name: &str) -> bool {
    name.split("::").all(identifier)
}

impl Workspace {
    fn providers(&mut self, file: &str, inc: &[String], check: bool) {
        let mut pending = vec![file.to_owned()];
        let mut seen = BTreeSet::from_iter(fs::canonicalize(file));
        while let Some(key) = pending.pop() {
            let imports: Vec<_> = self.docs[&key]
                .root()
                .children()
                .into_iter()
                .filter(|n| n.kind() == "use_statement")
                .map(|n| n.get("module"))
                .filter(|name| *name != "Kataron" && qualified(name))
                .flat_map(|name| {
                    let base = name.replace("::", "/");
                    std::iter::once(format!("{base}.pm")).chain(check.then(|| format!("{base}.pt")))
                })
                .collect();
            for rel in imports {
                let Some(path) = inc
                    .iter()
                    .map(|dir| Path::new(dir).join(&rel))
                    .find(|p| p.is_file())
                    .and_then(|p| p.canonicalize().ok())
                else {
                    continue;
                };
                if !seen.insert(path.clone()) {
                    continue;
                }
                let Ok(src) = fs::read_to_string(&path) else {
                    continue;
                };
                let interface = crate::source::is_interface(&path);
                if !interface && !src.contains("Kataron") {
                    continue;
                }
                let doc = Document::new(src);
                if interface
                    || doc
                        .root()
                        .children()
                        .iter()
                        .any(|n| n.kind() == "use_statement" && n.get("module") == "Kataron")
                {
                    let path = path.to_string_lossy().into_owned();
                    self.docs.insert(path.clone(), doc);
                    pending.push(path);
                }
            }
        }
    }

    #[doc(hidden)]
    pub fn emit_filter(&mut self, args: &[String], src: &str) -> Result<String, String> {
        let [file, pkg, line, unit, mode, backend, inc @ ..] = args else {
            return Err("invalid filter request".into());
        };
        if crate::source::is_interface(file) {
            return Err("a .pt interface cannot be run".into());
        }
        let line: usize = line.parse().map_err(|_| "invalid line")?;
        let unit = unit.parse().map_err(|_| "invalid unit")?;
        if !qualified(pkg) || line == 0 || line > 10_000_000 {
            return Err("invalid Perl source location".into());
        }
        if !matches!(mode.as_str(), "check" | "runtime" | "both") {
            return Err("unknown runtime".into());
        }
        let native = match backend.as_str() {
            "native" | "late" => true,
            "portable" => false,
            _ => return Err("unknown Perl backend".into()),
        };
        // Preserve the caller's namespace and diagnostic lines without
        // replaying any source already compiled by Perl.
        let prefix = format!("package {pkg};{}", "\n".repeat(line - 1));
        self.insert(file, format!("{prefix}{src}"));
        self.providers(file, inc, mode != "runtime");
        let (snap, mut proofs) = if mode == "both" && backend == "native" {
            self.runtime_snapshot()
        } else {
            (self.snapshot(), vec![])
        };
        self.validate_emission(&snap, false, mode == "runtime")?;
        if mode == "check" {
            return Ok(String::new());
        }
        let body = self.perl_body(file, &snap, native, unit, prefix.len())?;
        if !native {
            return Ok(format!("use Kataron::Boundary ();\n#line {line}\n{body}"));
        }
        proofs.retain(|p| p.file == *file);
        let prelude = self.proof_prelude(proofs)?;
        Ok(format!(
            "use Kataron::Runtime;\n{prelude}#line {line}\n{body}"
        ))
    }
}

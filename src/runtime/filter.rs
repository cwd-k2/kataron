//! Adapter for the unread portion of a Perl compilation unit. Perl owns
//! module loading and phase order. The checker reads providers as data only.
use crate::{Workspace, workspace::providers::qualified};

impl Workspace {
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
        self.load_providers(file, inc, mode != "runtime")
            .map_err(|e| e.to_string())?;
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

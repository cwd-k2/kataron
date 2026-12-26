//! Render only the unread portion of a Perl compilation unit.
use super::{Checked, emit::Output};
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Check,
    Runtime,
    Both,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Portable,
    Native,
    Late,
}
#[derive(Clone, Copy)]
pub struct Filter<'a> {
    pub file: &'a str,
    pub line: usize,
    pub unit: usize,
    pub start: usize,
    pub mode: Mode,
    pub backend: Backend,
    pub elide: bool,
}
impl Filter<'_> {
    pub fn render(self, checked: &Checked<'_>) -> Result<String, String> {
        let Self {
            file,
            line,
            unit,
            start,
            mode,
            backend,
            elide,
        } = self;
        let output = Output { checked, elide };
        output.validate_emission(false, mode == Mode::Runtime)?;
        if mode == Mode::Check {
            return Ok(String::new());
        }
        let native = backend != Backend::Portable;
        let body = output.perl_body(file, native, unit, start)?;
        let import = super::schema::runtime_import(native);
        if !native {
            return Ok(format!("{import}#line {line}\n{body}"));
        }
        let mut proofs = if elide && mode == Mode::Both && backend == Backend::Native {
            super::collect(checked)
        } else {
            Vec::new()
        };
        proofs.retain(|p| p.file == file);
        let prelude = output.proof_prelude(proofs)?;
        Ok(format!("{import}{prelude}#line {line}\n{body}"))
    }
}

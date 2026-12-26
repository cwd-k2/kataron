//! Lower typed declarations and writes using the analyzed storage bound.
use super::Emitter;
use crate::schema::descriptor;
use kataron::{syntax::Expr, types::Ty::*};

impl Emitter<'_> {
    pub(super) fn guard_write(&mut self, n: Expr<'_>, env: &str) -> Result<(), String> {
        let rt = self.boundary();
        if self.native
            && n.kind() == "variable_declaration"
            // Perl class fields accept only field attributes, not lexical Magic.
            && !n.text().starts_with("field ")
            && let Some(v) = n
                .field("variable")
                .filter(|v| v.kind() == "scalar" && v.contract().is_some())
        {
            let t = self.annotations.variable(v.span().start)?;
            self.guard_native(n, v, &t, env)?;
        }
        if n.kind() == "assignment_expression"
            && n.get("operator") == "="
            && let (Some(lhs), Some(rhs)) = (n.field("left"), n.field("right"))
        {
            let var = lhs.field("variable").unwrap_or(lhs);
            if let Some(t) = self.report.write_type(lhs.span().start) {
                if !matches!(t, Unknown | Any) {
                    self.edits.wrap(
                        rhs.span(),
                        format!(
                            "{rt}->checked({},{env},'element assignment',scalar(",
                            descriptor(t, self.checked)?
                        ),
                        "))",
                    );
                }
            } else if let Some(s) = self.report.at(var.span().start)
                && let Some(t) = self.report.storage_types().get(&s.def.span.start)
                && !(self.native && var.kind() == "scalar" && !matches!(t, Fn(_)))
                && !matches!(t, Unknown | Any)
                && matches!(var.kind(), "scalar" | "hash" | "array")
            {
                let desc = descriptor(t, self.checked)?;
                let (open, close) = match var.kind() {
                    "hash" => ("%{", "+{"),
                    "array" => ("@{", "["),
                    _ => ("", ""),
                };
                let end = match var.kind() {
                    "hash" => "} )}",
                    "array" => "] )}",
                    _ => "))",
                };
                self.edits.wrap(
                    rhs.span(),
                    format!(
                        "{open}{rt}->checked({desc},{env},'{} assignment',{}",
                        var.text(),
                        if close.is_empty() { "scalar(" } else { close }
                    ),
                    end,
                );
            }
        }
        Ok(())
    }
}

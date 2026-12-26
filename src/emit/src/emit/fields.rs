//! Perl owns native storage. Emit a final check in the class's lexical scope,
//! where private fields are visible, after the user's ADJUST blocks.
use super::*;
use crate::schema::descriptor;
use kataron::types::Ty::{Any, Unknown};

impl Output<'_> {
    pub(super) fn field_checks(
        &self,
        root: Expr<'_>,
        path: &str,
        native: bool,
        start: usize,
        edits: &mut Edits,
    ) -> Result<(), String> {
        let nodes = root.children();
        let storage = self.checked.reports[path].storage_types();
        let rt = boundary(native);
        for (i, class) in nodes.iter().enumerate().filter(|(_, n)| n.native_class()) {
            let body;
            let (statements, end) = if let Some(block) = class.child("block") {
                body = block.children();
                (body.as_slice(), block.span().end - 1)
            } else {
                let rest = &nodes[i + 1..];
                let len = rest
                    .iter()
                    .position(|n| matches!(n.kind(), "package_statement" | "eof_marker"))
                    .unwrap_or(rest.len());
                let Some(last) = rest[..len]
                    .iter()
                    .rev()
                    .find(|n| !matches!(n.kind(), "comment" | "pod"))
                else {
                    continue;
                };
                (&rest[..len], last.span().end)
            };
            if end <= start {
                continue;
            }
            let mut checks = String::new();
            for stmt in statements {
                if stmt.kind() != "expression_statement" {
                    continue;
                }
                let Some(field) = stmt.first().and_then(Expr::native_field) else {
                    continue;
                };
                let Some(ty) = storage.get(&field.span().start) else {
                    continue;
                };
                if matches!(ty, Unknown | Any) {
                    continue;
                }
                let desc = descriptor(ty, self.checked)?;
                let name = field.text();
                checks +=
                    &format!("{rt}->check({desc},{name},$__kataron_fields_{end},'field {name}'); ");
            }
            if !checks.is_empty() {
                edits.at(
                    end,
                    format!("; ADJUST {{ my $__kataron_fields_{end}=+{{}}; {checks}}} "),
                );
            }
        }
        Ok(())
    }
}

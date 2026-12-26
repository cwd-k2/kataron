//! Definite initialization on normal construction paths. A direct write
//! establishes presence only. Its value is checked by ordinary assignment.
use super::*;

enum Slot<'a> {
    Field(&'a str),
    Element(&'a str, &'a str),
}
impl Slot<'_> {
    fn root(&self) -> &str {
        match self {
            Self::Field(name) | Self::Element(name, _) => name,
        }
    }
    fn matches(&self, lhs: Expr<'_>) -> bool {
        match self {
            Self::Field(name) => {
                lhs.kind() == "scalar" && lhs.text().strip_prefix('$') == Some(name)
            }
            Self::Element(receiver, key) => {
                lhs.kind() == "hash_element_expression"
                    && lhs.first().is_some_and(|x| x.text() == *receiver)
                    && lhs.field("key").and_then(extension::literal) == Some(key)
            }
        }
    }
    fn shadowed(&self, lhs: Expr<'_>) -> bool {
        lhs.kind() == "variable_declaration"
            && lhs.child("scalar").is_some_and(|v| {
                v.text().trim_start_matches('$') == self.root().trim_start_matches('$')
            })
    }
    fn assigned(&self, block: Expr<'_>) -> bool {
        for stmt in block.children() {
            if stmt.kind() == "comment" {
                continue;
            }
            if stmt.kind() == "conditional_statement" {
                return stmt.child("block").is_some_and(|b| self.assigned(b))
                    && stmt
                        .child("else")
                        .and_then(|e| e.child("block"))
                        .is_some_and(|b| self.assigned(b));
            }
            if stmt.kind() != "expression_statement" {
                return false;
            }
            let Some(expr) = stmt.first() else {
                return false;
            };
            let lhs = expr.field("left").unwrap_or(expr);
            // Other control flow or a rebound receiver needs stronger evidence.
            if self.shadowed(lhs)
                || expr.kind() != "assignment_expression"
                || expr.get("operator") != "="
            {
                return false;
            }
            if self.matches(lhs) {
                return true;
            }
            if lhs.text() == self.root() {
                return false;
            }
        }
        false
    }
}

pub(super) fn initializes(stmt: Expr<'_>, name: &str, native: bool) -> bool {
    if native && stmt.kind() == "class_phaser_statement" {
        return stmt
            .child("block")
            .is_some_and(|body| Slot::Field(name).assigned(body));
    }
    if !native
        && stmt.kind() == "subroutine_declaration_statement"
        && stmt.get("name") == "BUILD"
        && let Some(param) = crate::source::params(stmt)
            .first()
            .and_then(|p| p.child("scalar"))
        && let Some(body) = stmt.field("body")
    {
        return Slot::Element(param.text(), name).assigned(body);
    }
    false
}

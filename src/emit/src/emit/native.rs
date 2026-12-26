//! Emit private dispatch metadata from resolved types. Complex calling
//! conventions use the ordinary Perl emitter, including callback wrappers.
use super::Emitter;
use crate::schema::{descriptor, quote};
use kataron::types::{Sig, Ty};
use kataron::{source, syntax::Expr, types::Ty::*};

pub(super) fn eligible(n: Expr<'_>, body: Expr<'_>, sig: &Sig) -> bool {
    // The grammar represents an empty signature as a prototype.
    let signature = n.child("signature").is_some()
        || n.child("prototype").is_some_and(|p| {
            p.text()
                .chars()
                .filter(|c| !c.is_whitespace())
                .eq("()".chars())
        });
    signature
        && !n.native_method()
        && sig.requires.is_empty()
        && source::params(n)
            .iter()
            .all(|p| p.kind() == "mandatory_parameter" && p.child("scalar").is_some())
        && !std::iter::once(&sig.ret)
            .chain(&sig.args)
            .any(|t| matches!(t, Unknown | Fn(_) | Tuple(_) | Constraint(..)))
        && supports_body(body)
}

// Check only operations belonging to this CV. The XS verifier checks the
// actual optree against the same policy before installing any hooks.
fn supports_body(body: Expr<'_>) -> bool {
    let mut pending = vec![body];
    while let Some(node) = pending.pop() {
        match node.kind() {
            "subroutine_declaration_statement" | "anonymous_subroutine_expression" => continue,
            "ERROR" => return false,
            kind if crate::schema::requires_wrapper(kind) => return false,
            _ => pending.extend(node.children()),
        }
    }
    true
}
impl Emitter<'_> {
    pub(super) fn bind_native(&mut self, n: Expr<'_>, name: &str, sig: &Sig) -> Result<(), String> {
        let id = n.span().start;
        // In statement position Perl can read an attributed anonymous
        // sub as a forward declaration. Force expression context.
        if n.field("name").is_none() {
            self.edits.at(id, "+".into());
        }
        let key = format!("{}_{id}", self.module);
        let qualified = quote(&source::qualify(self.pkg, name));
        let vars = sig
            .vars
            .iter()
            .map(|s| quote(s))
            .collect::<Vec<_>>()
            .join(",");
        let types = std::iter::once(&sig.ret)
            .chain(&sig.args)
            .map(|t| descriptor(t, self.checked))
            .collect::<Result<Vec<_>, _>>()?
            .join(",");
        self.edits.before_statement(
            self.statement,
            format!("BEGIN {{ Kataron::Runtime::plan('{key}',{qualified},[{vars}],{types}) }} "),
        );
        self.edits.at(
            n.field("name").map_or(id + 3, |name| name.span().end),
            format!(" :KataronPlan({key}) "),
        );
        Ok(())
    }
    pub(super) fn guard_native(
        &mut self,
        declaration: Expr<'_>,
        v: Expr<'_>,
        ty: &Ty,
        env: &str,
    ) -> Result<(), String> {
        if crate::schema::slot_type(ty) {
            self.edits.at(v.span().end, format!(" :KataronSlot({ty}) "));
        } else {
            // The lvalue owns the descriptor, even after the declaring
            // unit exits. No global slot IDs or per-file registry.
            let desc = descriptor(ty, self.checked)?;
            self.edits.wrap(
                declaration.span(),
                "Kataron::Runtime::guard(".into(),
                &format!(",{desc},{env})"),
            );
        }
        Ok(())
    }
}

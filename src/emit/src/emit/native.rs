//! Emit private dispatch metadata from resolved types. Complex calling
//! conventions use the ordinary Perl emitter, including callback wrappers.
use super::*;
use kataron::types::{Sig, Ty};

pub(super) fn eligible(n: Expr<'_>, body: Expr<'_>, sig: &Sig) -> bool {
    n.text()[..body.span().start - n.span().start].contains('(')
        && sig.requires.is_empty()
        && source::params(n)
            .iter()
            .all(|p| p.kind() == "mandatory_parameter" && p.child("scalar").is_some())
        && !std::iter::once(&sig.ret)
            .chain(&sig.args)
            .any(|t| matches!(t, Unknown | Fn(_) | Tuple(_) | Constraint(..)))
        && !["goto ", "defer ", "try {", "=~ s"]
            .iter()
            .any(|s| body.text().contains(s))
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
        self.edits.at(
            self.statement,
            format!("BEGIN {{ Kataron::Runtime::plan('{key}',{qualified},[{vars}],{types}) }} "),
        );
        self.edits.at(
            n.field("name").map_or(id + 3, |name| name.span().end),
            format!(" :KataronPlan({key}) "),
        );
        Ok(())
    }
    pub(super) fn guard_native(&mut self, v: Expr<'_>, ty: &Ty) -> Result<(), String> {
        let attr = if matches!(ty, Int | Num | Str | Bool | Undef) {
            format!("KataronSlot({ty})")
        } else {
            let key = format!("{}_{:x}", self.module, v.span().start);
            self.edits.at(
                self.statement,
                format!(
                    "BEGIN {{ Kataron::Runtime::guard('{key}',{}) }} ",
                    descriptor(ty, self.checked)?
                ),
            );
            format!("KataronGuard({key})")
        };
        self.edits.at(v.span().end, format!(" :{attr} "));
        Ok(())
    }
}

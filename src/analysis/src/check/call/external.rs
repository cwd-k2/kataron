//! A small read-only set of assumptions for unmodified Perl projects.
//! Resolve qualified names only. Never load code or use these as a proof.
use super::*;

pub(in crate::check) use crate::stdlib::api::Guard;
use crate::stdlib::api::{Contract, prototype};
impl Check<'_> {
    pub(in crate::check) fn external(&self, name: &str) -> Option<&'static Contract> {
        let key = self.imports.get(name).map_or(name, String::as_str);
        let spec = prototype(key)?;
        if self
            .idx
            .get(key)
            .or_else(|| self.idx.get(&qualify(&self.pkg, name)))
            .is_some_and(|f| f.annotated || spec.guard != Guard::Numeric)
        {
            return None;
        }
        Some(spec)
    }
    pub(in crate::check) fn assumed_call(
        &mut self,
        site: Expr<'_>,
        name: &str,
        args: &[Expr<'_>],
    ) -> Option<Ty> {
        let spec = self.external(name)?;
        if self.idx.contains_key(&qualify(&self.pkg, name)) {
            return None;
        }
        if args.len() < spec.min
            || spec
                .max
                .is_some_and(|max| args.len() > max || args.iter().copied().any(lists::spread_node))
        {
            return None;
        }
        // A unary prototype before a short-circuit operator guards
        // just its first operand. Let normal flow check the rest, once.
        if spec.guard == Guard::Numeric && site.kind() == "ambiguous_function_call_expression" {
            let root = args[0];
            let test = root.field("condition").unwrap_or(root);
            if matches!(test.get("operator"), "&&" | "||")
                && let Some(v) = test.field("left").filter(|v| v.kind() == "scalar")
            {
                self.body.tests.numeric_tests.insert(v.span().start);
                return Some(self.expr(root));
            }
        }
        // A unary prototype binds more tightly than == or !=. Without
        // prototype information Perl's source grammar groups the comparison
        // as the function argument. Visit the real operands exactly once.
        if spec.guard == Guard::Identity
            && site.kind() == "ambiguous_function_call_expression"
            && matches!(args[0].get("operator"), "==" | "!=")
            && args[0].field("right").is_some_and(|r| {
                self.external(r.get("function"))
                    .is_some_and(|s| s.guard == Guard::Identity)
            })
        {
            let left = args[0].field("left")?;
            let right = args[0].field("right")?;
            let a = self.scalar(left);
            let b = self.scalar(right);
            if matches!(a, Undef | Int | Num | Str | Bool) || b == Undef {
                self.out.emit(
                    site.span(),
                    "TypeMismatch",
                    "reference identity needs references",
                );
            }
            return Some(Bool);
        }
        let mut values = Vec::with_capacity(args.len());
        for &arg in args {
            let value = self.list_value(arg);
            if value == Never {
                return Some(Never);
            }
            values.push((arg, value));
        }
        Some(self.library_call(site, spec, &values, false, None))
    }
}

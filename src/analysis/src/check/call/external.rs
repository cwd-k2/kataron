//! A small read-only set of assumptions for unmodified Perl projects.
//! Resolve qualified names only. Never load code or use these as a proof.
use super::*;

use crate::stdlib::api::{Contract, prototype};
impl Check<'_> {
    fn external(&self, name: &str) -> Option<&'static Contract<'static>> {
        let key = self.imports.get(name).map_or(name, String::as_str);
        if self.idx.contains_key(key) || self.idx.contains_key(&qualify(&self.pkg, name)) {
            return None;
        }
        prototype(key)
    }
    pub(in crate::check) fn assumed_call(
        &mut self,
        site: Expr<'_>,
        name: &str,
        args: &[Expr<'_>],
    ) -> Option<Ty> {
        let spec = self.external(name)?;
        if args.len() < spec.min
            || spec
                .max
                .is_some_and(|max| args.len() > max || args.iter().copied().any(lists::spread_node))
        {
            return None;
        }
        // Recover the binding of a unary prototype. The grammar may have
        // grouped the entire infix expression as the first argument.
        if site.kind() == "ambiguous_function_call_expression"
            && let [root] = args
        {
            let test = root.field("condition").unwrap_or(*root);
            if let Some(guard) = &spec.refine
                && guard.before.contains(&test.get("operator"))
                && let Some(v) = test.field("left").filter(|v| v.kind() == "scalar")
            {
                self.body.tests.prototypes.insert(v.id(), spec);
                return Some(self.expr(*root));
            }
            let op = root.get("operator");
            if spec.paired.contains(&op)
                && let Some(right) = root.field("right")
                && self
                    .external(right.get("function"))
                    .is_some_and(|s| std::ptr::eq(s, spec))
                && let Some(left) = root.field("left")
            {
                let value = self.scalar(left);
                if value == Never {
                    return Some(Never);
                }
                let a = self.library_call(site, spec, &[(left, value)], false, None);
                self.body.tests.prototypes.insert(site.id(), spec);
                let b = self.scalar(right);
                return Some(if b == Never {
                    Never
                } else {
                    self.binary_at(*root, op, a, b, [Some(site), Some(right)])
                });
            }
        }
        let mut values = Vec::with_capacity(args.len());
        for &arg in args {
            let value = self.list_value(arg);
            if value == Never {
                return Some(Never);
            }
            values.push((arg, value));
        }
        if spec.refine.is_some() || !spec.paired.is_empty() {
            self.body.tests.prototypes.insert(site.id(), spec);
        }
        Some(self.library_call(site, spec, &values, false, None))
    }
}

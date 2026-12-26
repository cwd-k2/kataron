//! Distinguish a declared storage bound from evidence of initialization.
use super::*;
use index::classes::{Attribute, Initializer};

impl Check<'_> {
    pub(super) fn check_producer(&mut self, attr: &Attribute<'_>) {
        let Some(init) = attr.initializer else { return };
        let (site, actual) = match init {
            Initializer::Default(expr) => {
                let ty = if expr.kind() == "anonymous_subroutine_expression" {
                    let receiver = &self.names["__PACKAGE__"].body;
                    match self.closure(expr, std::slice::from_ref(receiver)) {
                        Fn(sig) => sig.ret,
                        _ => Unknown,
                    }
                } else {
                    self.scalar(expr)
                };
                (expr, ty)
            }
            Initializer::Builder(site) => {
                let method = crate::extension::literal(site)
                    .and_then(|name| self.hierarchy.resolve(&self.idx, &self.pkg, name));
                let Some(f) = method else {
                    self.out
                        .emit(site.span(), "Unchecked", "cannot resolve attribute builder");
                    return;
                };
                if f.minimum > 1 {
                    self.out
                        .emit(site.span(), "ArityMismatch", "builder requires arguments");
                }
                (site, f.sig.ret.clone())
            }
        };
        self.check_arg(site, &attr.ty, &actual, "attribute initializer");
    }
}

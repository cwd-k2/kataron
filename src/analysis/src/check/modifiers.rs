//! Check a literal modifier against its target without calling the framework.
use super::*;

impl Check<'_> {
    pub(super) fn check_modifier(&mut self, body: Expr<'_>, targets: Vec<String>, replaces: bool) {
        for target in targets {
            let Some(f) = self.hierarchy.resolve(&self.idx, &self.pkg, &target) else {
                self.closure(body, &[]);
                if replaces && self.hierarchy.is_role(&self.pkg) {
                    self.out.emit(
                        body.span(),
                        "Unchecked",
                        "modifier needs the consuming method contract",
                    );
                }
                continue;
            };
            let mut inputs = f.sig.args.clone();
            if replaces {
                inputs.insert(0, Fn(Box::new(f.sig.clone())));
            }
            if let Fn(actual) = self.closure(body, &inputs) {
                if body.child("signature").is_some() && actual.args.len() != inputs.len() {
                    self.out.emit(
                        body.span(),
                        "ArityMismatch",
                        format!("modifier for {target} expects {} parameters", inputs.len()),
                    );
                }
                if replaces {
                    self.check_arg(body, &f.sig.ret, &actual.ret, "modifier result");
                }
                if actual.effects.is_none() {
                    self.out
                        .emit(body.span(), "Unchecked", "unresolved modifier effects");
                }
            }
        }
    }
}

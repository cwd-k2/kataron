//! A library consuming text can call Perl's overload hook. This operation
//! neither converts the caller's storage nor establishes a Str refinement.
use super::*;

impl Check<'_> {
    // Native string literals share dispatch for object operands. Plain
    // Perl can also stringify non-objects outside a declared boundary.
    pub(in crate::check) fn interpolated_part(&mut self, site: Expr<'_>, ty: &Ty) {
        match ty {
            Union(arms) => {
                for arm in arms {
                    self.interpolated_part(site, arm);
                }
            }
            Object(..) | Generic(..) => self.interpolate(site, ty),
            _ => (),
        }
    }

    pub(super) fn interpolate(&mut self, site: Expr<'_>, actual: &Ty) {
        match actual {
            Union(arms) => {
                for arm in arms {
                    self.interpolate(site, arm);
                }
            }
            Object(class) | Generic(class, _) => {
                self.body.flow.facts.ambient.clear();
                if let Some(effects) = self.conversion_effects(actual, class) {
                    self.observe(site, "string conversion", &effects);
                    // The converter has no receiver writes. Effects on
                    // external state cannot rebind the caller's lexical.
                } else {
                    self.body.effects.mark_unknown();
                    self.escaped(site, false);
                    self.out.emit(
                        site.span(),
                        "Unchecked",
                        format!("cannot verify string conversion of {class}"),
                    );
                }
            }
            Unknown | Any | Var(_) => {
                self.body.effects.mark_unknown();
                // Transfer the obligation only when it is the original
                // argument. An anonymous unknown still needs a diagnostic.
                if *actual == Unknown
                    && let Some(input) = self.input_position(site)
                {
                    self.body.params.demands.interpolation.insert(input);
                    return;
                }
                self.out.emit(
                    site.span(),
                    "Unchecked",
                    "cannot verify interpolation input",
                );
            }
            _ => self.compare_value(
                site,
                &Str.join(Num).nullable(),
                actual,
                "interpolation input",
            ),
        }
    }

    fn conversion_effects(&self, actual: &Ty, class: &str) -> Option<Effects> {
        let dispatch = self.hierarchy.stringifier(&self.idx, class)?;
        let f = dispatch.function;
        if dispatch.modifier.active()
            || !f.annotated
            || f.generated.is_some()
            || f.minimum > 3
            || !f.mutates.is_empty()
        {
            return None;
        }
        // Unary stringification invokes the named method with the object,
        // undef and a false swap flag. Do not infer a hook from its spelling.
        let sig = self.guard_signature(f, actual)?;
        let [_, other, swap] = sig.args.as_slice() else {
            return None;
        };
        if other.accepts(&Undef) != Verdict::Ok
            || swap.accepts(&Str) != Verdict::Ok
            || sig.ret != Str
            || !sig.requires.is_empty()
        {
            return None;
        }
        sig.effects
            .filter(|e| e.vars.is_empty() && !e.has_products())
    }
}

//! Restrict only the tested receiver. A method's name alone never supplies
//! narrowing evidence. Every arm must declare its observable truth value.
use super::*;
impl Check<'_> {
    fn boolean_cases(&self, ty: &Ty, name: &str) -> Option<Vec<(Ty, bool)>> {
        self.union_members(ty, name)?
            .into_iter()
            .map(|(ty, dispatch)| {
                let method = dispatch.function;
                if dispatch.modifier.active()
                    || !method.annotated
                    || method.minimum > 1
                    || !method.sig.requires.is_empty()
                    || !method.mutates.is_empty()
                {
                    return None;
                }
                let sig = self.guard_signature(method, ty)?;
                let Constraint(base, p) = sig.ret else {
                    return None;
                };
                if *base != Bool {
                    return None;
                }
                match p.as_str() {
                    "$_" => Some((ty.clone(), true)),
                    "!$_" => Some((ty.clone(), false)),
                    _ => None,
                }
            })
            .collect()
    }
    pub(super) fn refine_instance(&mut self, cond: Expr<'_>, truth: bool) {
        let isa = cond.get("operator") == "isa";
        let Some(receiver) = cond
            .field(if isa { "left" } else { "invocant" })
            .filter(|n| n.kind() == "scalar")
        else {
            return;
        };
        let key = self.program.binding(receiver);
        let Some(slot) = self.env.get(&key) else {
            return;
        };
        let ty = &slot.current;
        let refined = if isa {
            let Some(right) = cond.field("right") else {
                return;
            };
            let Some(name) = crate::extension::literal(right)
                .or_else(|| (right.kind() == "bareword").then(|| right.text()))
            else {
                return;
            };
            let arms = match ty {
                Union(xs) => xs.as_slice(),
                t => std::slice::from_ref(t),
            };
            let mut kept = Never;
            for arm in arms {
                // A successful native isa test on an open input proves
                // only nominal membership. Failure leaves that input open.
                if matches!(arm, Unknown | Any) {
                    kept = kept.join(if truth {
                        Object(name.into())
                    } else {
                        arm.clone()
                    });
                    continue;
                }
                let Some(class) = arm.class_name() else {
                    return;
                };
                if self.lineage(class).any(|c| c == name) == truth {
                    kept = kept.join(arm.clone());
                } else if truth && self.lineage(name).any(|c| c == class) {
                    // A base instance might belong to a more specific class.
                    kept = kept.join(Object(name.into()));
                }
            }
            kept
        } else {
            if cond
                .field("arguments")
                .is_some_and(|args| !args.list().is_empty())
            {
                return;
            }
            let Some(cases) = self.boolean_cases(ty, cond.get("method")) else {
                return;
            };
            cases
                .into_iter()
                .filter_map(|(ty, b)| (b == truth).then_some(ty))
                .fold(Never, Ty::join)
        };
        if let Some(slot) = self.env.get_mut(&key) {
            slot.current = refined;
            slot.shape = None;
        }
    }
}

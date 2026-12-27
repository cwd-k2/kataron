//! Resolve all alternatives before evaluating any argument. Each branch
//! checks the same input state. Apply combined invalidations only afterwards.
use super::*;

impl<'a> Check<'a> {
    pub(in crate::check) fn union_members<'t>(
        &self,
        ty: &'t Ty,
        name: &str,
    ) -> Option<Vec<(&'t Ty, Dispatch<'a>)>> {
        let Union(arms) = ty else { return None };
        arms.iter()
            .map(|arm| {
                let dispatch = self
                    .hierarchy
                    .dispatch(&self.idx, arm.class_name()?, name)?;
                let f = dispatch.function;
                // Inferred methods may participate once the call contract
                // has stabilized. An inferred bottom is unsafe under overrides.
                (f.annotated
                    || (!matches!(f.sig.ret, Unknown | Never)
                        && !f.sig.ret.uncertain()
                        && !f.sig.args.iter().any(Ty::uncertain)))
                .then_some((arm, dispatch))
            })
            .collect()
    }

    pub(in crate::check) fn guard_signature(&self, f: &Function, arm: &Ty) -> Option<Sig> {
        let sig = self.receiver_signature(f, arm, arm.class_name());
        let mut bound = Bindings::new();
        sig.args.first()?.bind(arm, &mut bound);
        let specialized = sig.subst(&bound);
        (specialized.args[0].accepts(arm) == Verdict::Ok).then_some(specialized)
    }

    pub(super) fn call_union<'s>(
        &mut self,
        call: Call<'_, 's>,
        receiver: Expr<'s>,
        ty: &Ty,
        cases: Vec<(&Ty, Dispatch<'a>)>,
    ) -> Ty {
        let mut plans = vec![];
        for (arm, dispatch) in cases {
            let f = dispatch.function;
            let owner = arm.class_name();
            let member = self.specialize_member(call, &(receiver, arm.clone()), dispatch, owner);
            let mut plan = Resolution {
                owner: owner.map(str::to_owned),
                key: owner.map(|o| qualify(o, call.name)),
                recursive: self.note_recursion(f),
                ..Default::default()
            };
            plan.select_member(dispatch, member);
            plans.push((arm, plan));
        }
        // A shared callback contract can provide contextual parameter types.
        // Never choose a conflicting signature based on arm order.
        let context = plans
            .first()
            .and_then(|(_, p)| p.target.signature())
            .filter(|sig| {
                plans.iter().all(|(_, p)| {
                    p.target.signature().is_some_and(|s| {
                        s.sig.args.get(1..) == sig.sig.args.get(1..) && s.sig.vars == sig.sig.vars
                    })
                })
            });
        let mut args = vec![(receiver, ty.clone())];
        let Some(positions) = self.arguments(call.name, call.nodes, context, false, &mut args)
        else {
            return Never;
        };
        for (site, actual) in &args {
            if matches!(actual, Fn(_)) {
                self.invoke_callback(*site);
            }
        }
        let mut writes = BTreeSet::new();
        let mut result = Never;
        for (arm, mut plan) in plans {
            let mut branch = args.clone();
            branch[0].1 = arm.clone();
            if let Err(error) = self.refine_call(call, &mut plan, &branch) {
                self.out.emit(call.site.span(), "InvalidDerivation", error);
                result = Unknown;
            }
            if matches!(positions, Positions::Exact) {
                self.specialize_result(call, &mut plan, &branch);
            }
            writes.append(&mut plan.mutates);
            let branch_result = self.finish_call(call, plan, branch, positions);
            result = result.join(branch_result);
        }
        if let Positions::Prefix(n) = positions {
            args.truncate(n)
        }
        self.invalidate_writes(call.site, &args, writes);
        result
    }
}

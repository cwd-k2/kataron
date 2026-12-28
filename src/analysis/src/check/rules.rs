use crate::types::{Judgment, Ty, Ty::*, Verdict};

fn integral(t: &Ty, given: &[Judgment]) -> bool {
    crate::subtype::check(t, &Int, given, None) == Verdict::Ok
}

pub(super) fn negate(t: Ty, given: &[Judgment]) -> Ty {
    match t {
        Constraint(..) | Var(_) if integral(&t, given) => Int,
        Constraint(..) | Var(_) if crate::subtype::check(&t, &Num, given, None) == Verdict::Ok => {
            Num
        }
        Constraint(..) | Var(_) => Unknown,
        Union(ts) => ts
            .into_iter()
            .map(|t| negate(t, given))
            .fold(Never, Ty::join),
        _ => t,
    }
}

pub(super) use crate::stdlib::policy::binary;

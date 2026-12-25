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

pub(super) fn binary(op: &str, a: Ty, b: Ty, given: &[Judgment]) -> Ty {
    match op {
        "//" => {
            if a == Undef {
                b
            } else if a == Unknown {
                Unknown
            } else if a.defined() == a {
                a
            } else {
                a.defined().join(b)
            }
        }
        "||" | "or" => a.defined().join(b),
        "&&" | "and" => a.join(b),
        "<<" | ">>" | "&" | "|" | "^" if a == Int && b == Int => Int,
        "/" | "**" => Num,
        "+" | "-" | "*" | "%" => {
            // Undef still triggers the operand diagnostic. If execution
            // continues, Perl converts it to integer zero.
            if integral(&a.defined(), given) && integral(&b.defined(), given) {
                Int
            } else {
                Num
            }
        }
        "<=>" => {
            if integral(&a, given) && integral(&b, given) {
                Int
            } else {
                Int.nullable()
            }
        }
        "cmp" => Int,
        "." | "x" => Str,
        "==" | "!=" | ">=" | "<=" | "<" | ">" | "eq" | "ne" | "lt" | "gt" | "le" | "ge" | "=~"
        | "!~" | "xor" => Bool,
        _ => Unknown,
    }
}

use crate::types::{Ty, Ty::*, Verdict};

fn integral(t: &Ty) -> bool {
    Int.accepts(t) == Verdict::Ok
}

pub(super) fn negate(t: Ty) -> Ty {
    match t {
        Refined(..) if integral(&t) => Int,
        Refined(..) if Num.accepts(&t) == Verdict::Ok => Num,
        Refined(..) => Unknown,
        Union(ts) => ts.into_iter().map(negate).fold(Never, Ty::join),
        _ => t,
    }
}

pub(super) fn binary(op: &str, a: Ty, b: Ty) -> Ty {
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
        "/" | "**" => Num,
        "+" | "-" | "*" | "%" => {
            if integral(&a) && integral(&b) {
                Int
            } else {
                Num
            }
        }
        "<=>" => {
            if integral(&a) && integral(&b) {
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

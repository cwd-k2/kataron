use crate::types::{Ty, Ty::*};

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
            if a == Int && b == Int {
                Int
            } else {
                Num
            }
        }
        "<=>" => {
            if a == Int && b == Int {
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

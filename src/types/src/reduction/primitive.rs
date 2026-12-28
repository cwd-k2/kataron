//! Finite sequences retain position information. A homogeneous sequence
//! describes an unknown length. Slicing it cannot establish a minimum size.
use super::{Kind, Result, Value};
use crate::Ty::{self, *};

macro_rules! result_kind {
    (($($k:ident),+)) => {Kind::Product(vec![$(Kind::$k),+])};
    ($k:ident) => {Kind::$k}
}
macro_rules! primitives {
    ($($tag:ident $name:literal ($($arg:ident),*) -> $ret:tt),+ $(,)?) => {
        #[derive(Debug,Clone,Copy,PartialEq,Eq)]
        pub enum Primitive {Map,$($tag),+}
        impl Primitive {
            pub fn parse(name:&str)->Option<Self>{
                match name {"map"=>Some(Self::Map),$($name=>Some(Self::$tag),)+ _=>None}
            }
            pub fn signature(self)->(Vec<Kind>,Kind){
                match self {
                    Self::Map => (vec![Kind::arrow(vec![Kind::Type], Kind::Type),Kind::Seq],Kind::Seq),
                    $(Self::$tag=>(vec![$(Kind::$arg),*],result_kind!($ret))),+}
            }
        }
    }
}
primitives! {
    EffectUnion "effect_union" (Effect,Effect) -> Effect,
    EffectCommon "effect_common" (Effect,Effect) -> Effect,
    EffectWithout "effect_without" (Effect,Effect) -> Effect,
    Singleton "singleton" (Type) -> Seq,
    Sequence "sequence" (Type) -> Seq,
    Take "take" (Seq,Int) -> Seq,
    Drop "drop" (Seq,Int) -> Seq,
    Concat "concat" (Seq,Seq) -> Seq,
    Reverse "reverse" (Seq) -> Seq,
    Index "lookup_index" (Seq,Int) -> (Type,Bool),
    Elements "elements" (Seq) -> Type,
    OpenCode "open_code" () -> Type,
    Not "not" (Bool) -> Bool,
    And "and" (Bool,Bool) -> Bool,
    Or "or" (Bool,Bool) -> Bool,
    IsRef "is_ref" (Type) -> Bool,
    IsPlain "is_plain" (Type) -> Bool,
    SameType "same_type" (Type,Type) -> Bool,
    Opaque "opaque" (Type) -> Bool,
    Definite "definite" (Type) -> Bool,
    Defined "defined" (Type) -> Type,
    Nullable "nullable" (Type) -> Type,
    Join "join" (Type,Type) -> Type,
    Field "lookup_field" (Type,Str) -> (Type,Bool),
    Length "length" (Seq) -> Int,
    Neg "neg" (Int) -> Int,
    Sub "sub" (Int,Int) -> Int,
    Mul "mul" (Int,Int) -> Int,
    Div "div" (Int,Int) -> Int,
    Rem "rem" (Int,Int) -> Int,
    Eq "eq" (Int,Int) -> Bool,
    Ne "ne" (Int,Int) -> Bool,
    Lt "lt" (Int,Int) -> Bool,
    Le "le" (Int,Int) -> Bool,
    Gt "gt" (Int,Int) -> Bool,
    Ge "ge" (Int,Int) -> Bool,
    Add "add" (Int,Int) -> Int,
}
pub fn elements(t: Ty) -> Ty {
    match t {
        Tuple(xs) => xs.into_iter().fold(Never, Ty::join),
        Array(t) => *t,
        other => other,
    }
}
fn position(i: isize, len: usize) -> Option<usize> {
    if i < 0 {
        len.checked_sub(i.unsigned_abs())
    } else {
        Some(i as usize)
    }
}

fn slot(value: Ty, optional: bool) -> Value {
    Value::Product(vec![Value::Type(value), Value::Bool(optional)])
}

impl Primitive {
    pub fn comparison(token: &str) -> Option<Self> {
        Some(match token {
            "==" => Self::Eq,
            "!=" => Self::Ne,
            "<=" => Self::Le,
            ">=" => Self::Ge,
            "<" => Self::Lt,
            ">" => Self::Gt,
            _ => return None,
        })
    }

    pub(super) fn eval(self, args: Vec<Value>, budget: &mut super::Budget) -> Result<Value> {
        use Primitive::*;
        use Value::{Int, Seq, Str, Type};
        if self == OpenCode {
            return Ok(Type(Ty::open_code()));
        }
        let mut args = args.into_iter();
        let a = args.next().ok_or("missing operand")?;
        let b = args.next();
        Ok(match (self, a, b) {
            (
                EffectUnion | EffectCommon | EffectWithout,
                Value::Effect(mut left),
                Some(Value::Effect(right)),
            ) => {
                if self == EffectUnion {
                    left.extend(&right);
                } else {
                    left = left.product(right, self == EffectCommon);
                }
                if left.cost() > 1024 {
                    return Err("effect expression limit".into());
                }
                Value::Effect(left)
            }
            (Map, Value::Function(f), Some(Seq(xs))) => {
                let mut map = |t| budget.call(&f, vec![Type(t)])?.ty();
                Seq(match xs {
                    Tuple(items) => Tuple(items.into_iter().map(map).collect::<Result<_>>()?),
                    Array(item) => map(*item)?.array(),
                    _ => return Err("expected sequence".into()),
                })
            }
            (Singleton, Type(t), _) => Seq(Tuple(vec![t])),
            (Sequence, Type(TupleRef(xs) | Tuple(xs)), _) => Seq(Tuple(xs)),
            (Sequence, Type(t @ Array(_)), _) => Seq(t),
            (Take | Drop, Seq(Tuple(mut xs)), Some(Int(i))) => {
                let Some(i) = i else {
                    return Ok(Seq(elements(Tuple(xs)).array()));
                };
                // A split always has a boundary, including before the first
                // item. Element lookup, in contrast, can miss at either end.
                let boundary = position(i, xs.len()).unwrap_or(0).min(xs.len());
                let tail = xs.split_off(boundary);
                Seq(Tuple(if matches!(self, Take) { xs } else { tail }))
            }
            (Take | Drop, Seq(t), _) => Seq(t),
            (Concat, Seq(Tuple(mut xs)), Some(Seq(Tuple(ys)))) if xs.len() + ys.len() <= 256 => {
                xs.extend(ys);
                Seq(Tuple(xs))
            }
            (Concat, Seq(a), Some(Seq(b))) => Seq(elements(a).join(elements(b)).array()),
            (Reverse, Seq(mut seq), _) => {
                if let Tuple(items) = &mut seq {
                    items.reverse()
                }
                Seq(seq)
            }
            (Index, Seq(Tuple(xs)), Some(Int(Some(i)))) => {
                match position(i, xs.len()).and_then(|n| xs.get(n)) {
                    Some(t) => slot(t.clone(), false),
                    None => slot(Never, true),
                }
            }
            (Index, Seq(t), _) => slot(elements(t), true),
            (Elements, Seq(t), _) => Type(elements(t)),
            (Not, Value::Bool(x), _) => Value::Bool(!x),
            (And, Value::Bool(x), Some(Value::Bool(y))) => Value::Bool(x && y),
            (Or, Value::Bool(x), Some(Value::Bool(y))) => Value::Bool(x || y),
            (IsRef, Type(t), _) => Value::Bool(t.is_reference()),
            (IsPlain, Type(t), _) => {
                Value::Bool(t.representation() == Some(crate::Representation::Plain))
            }
            (SameType, Type(a), Some(Type(b))) => {
                if a != b && (a.symbolic() || b.symbolic()) {
                    return Err("type comparison requires concrete arguments".into());
                }
                Value::Bool(a == b)
            }
            (Opaque, Type(t), _) => Value::Bool(t == Unknown),
            (Definite, Type(t), _) => Value::Bool(t.definitely_defined()),
            (Defined, Type(t), _) => Type(t.defined()),
            (Nullable, Type(t), _) => Type(t.nullable()),
            (Join, Type(a), Some(Type(b))) => Type(a.join(b)),
            (Field, Type(t), Some(Str(k))) => match t {
                Record(fs) | Open(fs, _) => {
                    let (ty, optional) = fs.get(&k).ok_or_else(|| format!("unknown field {k}"))?;
                    slot(ty.clone(), *optional)
                }
                Hash(t) => slot(*t, true),
                _ => return Err("field requires a record or hash".into()),
            },
            (Length, Seq(Tuple(xs)), _) => Int(Some(xs.len() as isize)),
            (Length, Seq(_), _) => Int(None),
            (Neg, Int(n), _) => Int(n
                .map(|i| i.checked_neg().ok_or("integer overflow"))
                .transpose()?),
            (Eq | Ne | Lt | Le | Gt | Ge, Int(a), Some(Int(b))) => {
                let (a, b) = a.zip(b).ok_or("unknown comparison")?;
                Value::Bool(match self {
                    Eq => a == b,
                    Ne => a != b,
                    Lt => a < b,
                    Le => a <= b,
                    Gt => a > b,
                    _ => a >= b,
                })
            }
            (_, Int(a), Some(Int(b))) => Int(a
                .zip(b)
                .map(|(a, b)| {
                    match self {
                        Add => a.checked_add(b),
                        Sub => a.checked_sub(b),
                        Mul => a.checked_mul(b),
                        Div => a.checked_div(b),
                        Rem => a.checked_rem(b),
                        _ => None,
                    }
                    .ok_or("integer overflow or undefined operation")
                })
                .transpose()?),
            _ => return Err("invalid operand kinds".into()),
        })
    }
}

//! Finite sequences retain position information. A homogeneous sequence
//! describes an unknown length. Slicing it cannot establish a minimum size.
use super::{Kind, Result, Value};
use crate::types::Ty::{self, *};

macro_rules! primitives {
    ($($tag:ident $name:literal ($($arg:ident),*) -> $ret:ident),+ $(,)?) => {
        #[derive(Debug,Clone,Copy)]
        pub(super) enum Primitive {$($tag),+}
        impl Primitive {
            pub(super) fn parse(name:&str)->Option<Self>{
                match name {$($name=>Some(Self::$tag),)+ _=>None}
            }
            pub(super) fn signature(self)->(&'static [Kind],Kind){
                match self {$(Self::$tag=>(&[$(Kind::$arg),*],Kind::$ret)),+}
            }
        }
    }
}
primitives! {
    Take "take" (Seq,Index) -> Seq,
    Drop "drop" (Seq,Index) -> Seq,
    Concat "concat" (Seq,Seq) -> Seq,
    Reverse "reverse" (Seq) -> Seq,
    At "at" (Seq,Index) -> Type,
    Elements "elements" (Seq) -> Type,
    Defined "defined" (Type) -> Type,
    Nullable "nullable" (Type) -> Type,
    Join "join" (Type,Type) -> Type,
    Field "field" (Type,Key) -> Type,
    MapDefined "map_defined" (Seq) -> Seq,
    MapNullable "map_nullable" (Seq) -> Seq,
    Length "length" (Seq) -> Index,
    Add "add" (Index,Index) -> Index,
    Min "min" (Index,Index) -> Index,
    Max "max" (Index,Index) -> Index,
    DivideUp "ceil_div" (Index,Index) -> Index,
}
pub(crate) fn elements(t: Ty) -> Ty {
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

impl Primitive {
    pub(super) fn eval(self, args: Vec<Value>) -> Result<Value> {
        use Primitive::*;
        use Value::{Index, Key, Seq, Type};
        let mut args = args.into_iter();
        let a = args.next().unwrap();
        let b = args.next();
        Ok(match (self, a, b) {
            (Take | Drop, Seq(Tuple(mut xs)), Some(Index(i))) => {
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
            (At, Seq(Tuple(xs)), Some(Index(Some(i)))) => Type(
                position(i, xs.len())
                    .and_then(|n| xs.get(n))
                    .cloned()
                    .unwrap_or(Undef),
            ),
            (At, Seq(t), _) => Type(elements(t).nullable()),
            (Elements, Seq(t), _) => Type(elements(t)),
            (Defined, Type(t), _) => Type(t.defined()),
            (Nullable, Type(t), _) => Type(t.nullable()),
            (Join, Type(a), Some(Type(b))) => Type(a.join(b)),
            (Field, Type(t), Some(Key(k))) => Type(match t {
                Record(fs) | Open(fs, _) => {
                    let (ty, optional) = fs.get(&k).ok_or_else(|| format!("unknown field {k}"))?;
                    if *optional {
                        ty.clone().nullable()
                    } else {
                        ty.clone()
                    }
                }
                Hash(t) => t.nullable(),
                _ => return Err("field requires a record or hash".into()),
            }),
            (MapDefined | MapNullable, Seq(s), _) => {
                let map = |t: Ty| {
                    if matches!(self, MapDefined) {
                        t.defined()
                    } else {
                        t.nullable()
                    }
                };
                Seq(match s {
                    Tuple(xs) => Tuple(xs.into_iter().map(map).collect()),
                    Array(t) => map(*t).array(),
                    _ => return Err("expected sequence".into()),
                })
            }
            (Length, Seq(Tuple(xs)), _) => Index(Some(xs.len() as isize)),
            (Length, Seq(_), _) => Index(None),
            (_, Index(a), Some(Index(b))) => Index(a.zip(b).and_then(|(a, b)| match self {
                Add => a.checked_add(b),
                Min => Some(a.min(b)),
                Max => Some(a.max(b)),
                DivideUp if a >= 0 && b > 0 => Some((a as usize).div_ceil(b as usize) as isize),
                _ => None,
            })),
            _ => return Err("invalid operand kinds".into()),
        })
    }
}

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};
pub type Fields = BTreeMap<String, (Ty, bool)>;
pub type Bindings = BTreeMap<String, Ty>;
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ty {
    Unknown,
    Any,
    Never,
    Void,
    Undef,
    Int,
    Num,
    Str,
    Bool,
    Var(String),
    Named(String),
    Refined(String, Box<Ty>),
    Array(Box<Ty>),
    Hash(Box<Ty>),
    Record(Fields),
    Union(Vec<Ty>),
    Fn(Box<Sig>),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sig {
    pub vars: Vec<String>,
    pub args: Vec<Ty>,
    pub ret: Ty,
    pub effects: Option<BTreeSet<String>>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Ok,
    Unchecked,
    Error,
}
use Ty::*;
impl Verdict {
    pub fn and(self, other: Self) -> Self {
        use Verdict::*;
        match (self, other) {
            (Error, _) | (_, Error) => Error,
            (Unchecked, _) | (_, Unchecked) => Unchecked,
            _ => Ok,
        }
    }
}
impl Ty {
    pub fn array(self) -> Self {
        Array(Box::new(self))
    }
    pub fn nullable(self) -> Self {
        self.join(Undef)
    }
    pub fn defined(&self) -> Self {
        match self {
            Undef => Never,
            Union(xs) => xs
                .iter()
                .filter(|t| **t != Undef)
                .cloned()
                .fold(Never, Self::join),
            _ => self.clone(),
        }
    }
    pub fn join(self, other: Self) -> Self {
        if self == other || other == Never {
            return self;
        }
        if self == Never {
            return other;
        }
        if self == Unknown || other == Unknown {
            return Unknown;
        }
        if self == Any || other == Any {
            return Any;
        }
        let mut v = match self {
            Union(xs) => xs,
            t => vec![t],
        };
        for t in match other {
            Union(xs) => xs,
            t => vec![t],
        } {
            if v.contains(&t) || t == Int && v.contains(&Num) {
                continue;
            }
            if t == Num {
                v.retain(|i| *i != Int)
            }
            v.push(t)
        }
        v.sort_by_key(|a| (*a == Undef, a.to_string()));
        if v.len() == 1 {
            v.pop().unwrap()
        } else {
            Union(v)
        }
    }
    pub fn accepts(&self, actual: &Self) -> Verdict {
        use Verdict::*;
        if *actual == Never || *self == Any {
            return Ok;
        }
        if *actual == Unknown || *self == Unknown {
            return Unchecked;
        }
        if self == actual {
            return Ok;
        }
        match (self, actual) {
            (Num, Int) => Ok,
            (_, Union(ts)) => ts.iter().fold(Ok, |v, t| v.and(self.accepts(t))),
            (Union(ts), _) => {
                ts.iter()
                    .map(|t| t.accepts(actual))
                    .fold(Error, |v, w| match (v, w) {
                        (Ok, _) | (_, Ok) => Ok,
                        (Unchecked, _) | (_, Unchecked) => Unchecked,
                        _ => Error,
                    })
            }
            (_, Refined(_, base)) => self.accepts(base),
            // Shared mutable locations permit reads AND writes.
            (Array(a), Array(b)) | (Hash(a), Hash(b)) => a.accepts(b).and(b.accepts(a)),
            (Record(a), Record(b)) => a.iter().fold(Ok, |v, (k, (t, optional))| {
                v.and(match b.get(k) {
                    Some((u, o)) if o == optional => t.accepts(u).and(u.accepts(t)),
                    None if *optional => Unchecked,
                    _ => Error,
                })
            }),
            (Fn(a), Fn(b)) if a.args.len() == b.args.len() => {
                let effects = match (&a.effects, &b.effects) {
                    (Some(_), None) => Unchecked,
                    (Some(max), Some(got)) if !got.is_subset(max) => Error,
                    _ => Ok,
                };
                a.args
                    .iter()
                    .zip(&b.args)
                    .fold(effects.and(a.ret.accepts(&b.ret)), |v, (x, y)| {
                        v.and(y.accepts(x))
                    })
            }
            _ => Error,
        }
    }
    pub fn bind(&self, actual: &Self, map: &mut Bindings) {
        match (self, actual) {
            (Var(v), _) if *actual != Unknown => {
                map.entry(v.clone()).or_insert_with(|| actual.clone());
            }
            (Array(a), Array(b)) | (Hash(a), Hash(b)) => a.bind(b, map),
            (Record(a), Record(b)) => {
                for (k, (t, _)) in a {
                    if let Some((u, _)) = b.get(k) {
                        t.bind(u, map)
                    }
                }
            }
            (Union(xs), _) if *actual != Undef => {
                for x in xs {
                    if *x != Undef {
                        x.bind(&actual.defined(), map)
                    }
                }
            }
            (Fn(a), Fn(b)) => {
                for (x, y) in a.args.iter().zip(&b.args) {
                    x.bind(y, map)
                }
                a.ret.bind(&b.ret, map)
            }
            _ => {}
        }
    }
    pub fn subst(&self, map: &Bindings) -> Self {
        match self {
            Var(v) => map.get(v).cloned().unwrap_or(Unknown),
            Array(t) => t.subst(map).array(),
            Hash(t) => Hash(Box::new(t.subst(map))),
            Union(xs) => xs.iter().map(|x| x.subst(map)).fold(Never, Self::join),
            Record(fs) => Record(
                fs.iter()
                    .map(|(k, (t, o))| (k.clone(), (t.subst(map), *o)))
                    .collect(),
            ),
            Fn(s) => Fn(Box::new(s.subst(map))),
            _ => self.clone(),
        }
    }
}
impl Sig {
    pub fn subst(&self, m: &Bindings) -> Self {
        Self {
            vars: vec![],
            args: self.args.iter().map(|t| t.subst(m)).collect(),
            ret: self.ret.subst(m),
            effects: self.effects.clone(),
        }
    }
}
fn rendered<T: fmt::Display>(xs: &[T], sep: &str) -> String {
    xs.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(sep)
}
impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Named(n) | Var(n) | Refined(n, _) => write!(f, "{n}"),
            Array(t) => write!(f, "[{t}]"),
            Hash(t) => write!(f, "{{{t}}}"),
            Record(fs) => write!(
                f,
                "{{{}}}",
                fs.iter()
                    .map(|(k, (t, o))| format!("{}{}: {}", k, if *o { "?" } else { "" }, t))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Union(ts) if ts.last() == Some(&Undef) && ts.len() >= 2 => {
                let present = &ts[..ts.len() - 1];
                if present.len() == 1 {
                    write!(f, "{}?", present[0])
                } else {
                    write!(f, "({})?", rendered(present, " | "))
                }
            }
            Union(ts) => write!(f, "{}", rendered(ts, " | ")),
            Fn(s) => write!(f, "({s})"),
            t => write!(f, "{t:?}"),
        }
    }
}
impl fmt::Display for Sig {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if !self.vars.is_empty() {
            write!(f, "<{}> ", rendered(&self.vars, ", "))?
        }
        if !self.args.is_empty() {
            write!(f, "{} ", rendered(&self.args, ", "))?
        }
        write!(f, "-> {}", self.ret)?;
        if let Some(e) = &self.effects {
            write!(
                f,
                " ![{}]",
                e.iter().cloned().collect::<Vec<_>>().join(", ")
            )?
        }
        Ok(())
    }
}

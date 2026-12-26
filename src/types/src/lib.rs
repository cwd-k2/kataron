//! The type algebra has no source, workspace or parser dependencies.
mod display;
mod effects;
mod lattice;
mod notation;
pub mod subtype;
pub use effects::Effects;
mod instantiate;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};
pub type Fields = BTreeMap<String, (Ty, bool)>;
pub type Bindings = BTreeMap<String, Ty>;
/// Definitions in scope are distinct from per-call substitutions.
pub type Names = BTreeMap<String, Definition>;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    pub requires: Vec<Judgment>,
    pub params: Vec<String>,
    pub body: Ty,
}
impl From<Ty> for Definition {
    fn from(body: Ty) -> Self {
        Self {
            requires: vec![],
            params: vec![],
            body,
        }
    }
}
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
    /// A blessed value with a known interface but opaque storage.
    Object(String),
    /// A vacant slot is a parameter absent from this constructor's payload.
    Data(String, Vec<Option<Ty>>),
    Tuple(Vec<Ty>),
    TupleRef(Vec<Ty>),
    ScalarRef(Box<Ty>),
    Storage(Box<Ty>),
    Context(Box<Ty>, Box<Ty>),
    Intersection(Vec<Ty>),
    Constraint(Box<Ty>, String),
    Array(Box<Ty>),
    Hash(Box<Ty>),
    Record(Fields),
    Open(Fields, String),
    /// Only legal as a predicate argument or a substitution.
    EffectSet(Effects),
    Apply(String, Vec<Ty>),
    Constructor(Box<Definition>),
    Static(Box<Static>),
    Union(Vec<Ty>),
    Fn(Box<Sig>),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Static {
    Predicate(Ty, String),
    Proposition(Vec<Judgment>),
    Kind(String, String),
    EffectFunction(String),
    Evidence(Vec<Judgment>),
    Value(Ty),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Judgment {
    Or(Vec<Vec<Judgment>>),
    Implies(Vec<Judgment>, Vec<Judgment>),
    Decision(String, String, String),
    Condition(String),
    Subtype(Ty, Ty),
    Predicate(String, Vec<Ty>),
    Effects(Option<Effects>, Option<Effects>),
}
impl Judgment {
    pub fn subst(&self, m: &Bindings) -> Self {
        match self {
            Self::Decision(..) => self.clone(),
            Self::Or(arms) => Self::Or(
                arms.iter()
                    .map(|xs| xs.iter().map(|g| g.subst(m)).collect())
                    .collect(),
            ),
            Self::Implies(a, b) => Self::Implies(
                a.iter().map(|g| g.subst(m)).collect(),
                b.iter().map(|g| g.subst(m)).collect(),
            ),
            Self::Effects(a, b) => Self::Effects(
                a.as_ref().and_then(|s| s.subst(m)),
                b.as_ref().and_then(|s| s.subst(m)),
            ),
            Self::Condition(c) => Self::Condition(c.clone()),
            Self::Subtype(a, b) => Self::Subtype(a.subst(m), b.subst(m)),
            Self::Predicate(n, ts) => {
                Self::Predicate(n.clone(), ts.iter().map(|t| t.subst(m)).collect())
            }
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sig {
    /// Perl closures without signatures accept an open argument list.
    pub implicit_args: bool,
    pub requires: Vec<Judgment>,
    pub vars: Vec<String>,
    pub args: Vec<Ty>,
    pub ret: Ty,
    pub effects: Option<Effects>,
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
    pub fn reference_kind(&self) -> Option<&'static str> {
        match self {
            Array(_) | TupleRef(_) => Some("ARRAY"),
            Hash(_) | Record(_) | Open(..) => Some("HASH"),
            ScalarRef(_) => Some("SCALAR"),
            Fn(_) => Some("CODE"),
            Int | Num | Str | Bool | Undef => Some(""),
            _ => None,
        }
    }

    pub fn array(self) -> Self {
        Array(Box::new(self))
    }
    pub fn nullable(self) -> Self {
        self.join(Undef)
    }
    // A type variable, Any or an unchecked result can still include undef.
    // A reference itself is defined even when its payload is not.
    pub fn definitely_defined(&self) -> bool {
        match self {
            Int | Num | Str | Bool | Object(_) | Array(_) | Hash(_) | Record(_) | Open(..)
            | TupleRef(_) | ScalarRef(_) | Fn(_) => true,
            Union(arms) => !arms.is_empty() && arms.iter().all(Self::definitely_defined),
            _ => false,
        }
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
    pub fn open_code() -> Self {
        Self::open_code_returning(Unknown)
    }
    pub fn open_code_returning(ret: Ty) -> Self {
        Fn(Box::new(Sig {
            vars: vec![],
            args: vec![],
            implicit_args: true,
            ret,
            requires: vec![],
            effects: None,
        }))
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
        // Branches producing different tags can jointly determine the family.
        // Two occupied slots must agree because a payload can be mutable.
        if let (Data(n, xs), Data(m, ys)) = (&self, &other)
            && n == m
            && xs.len() == ys.len()
            && xs
                .iter()
                .zip(ys)
                .all(|(x, y)| x.is_none() || y.is_none() || x == y)
        {
            return Data(
                n.clone(),
                xs.iter()
                    .zip(ys)
                    .map(|(x, y)| x.clone().or_else(|| y.clone()))
                    .collect(),
            );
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
        crate::subtype::check(actual, self, &[], None)
    }
    pub fn uncertain(&self) -> bool {
        match self {
            Unknown => true,
            Context(s, l) => s.uncertain() || l.uncertain(),
            Storage(t) | ScalarRef(t) | Constraint(t, _) | Array(t) | Hash(t) => t.uncertain(),
            Data(_, args) => args.iter().flatten().any(Self::uncertain),
            Open(fs, _) | Record(fs) => fs.values().any(|(t, _)| t.uncertain()),
            Apply(_, ts) | Intersection(ts) | Tuple(ts) | TupleRef(ts) | Union(ts) => {
                ts.iter().any(Self::uncertain)
            }
            Fn(s) => s.args.iter().any(Self::uncertain) || s.ret.uncertain(),
            _ => false,
        }
    }
}

/// Value selected by scalar or list context.
pub fn contexts(scalar: Ty, list: Ty) -> Ty {
    Ty::Context(Box::new(scalar), Box::new(list))
}

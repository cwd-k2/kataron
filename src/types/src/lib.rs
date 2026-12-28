//! The type algebra has no source, workspace or parser dependencies.
mod display;
mod effects;
mod lattice;
mod notation;
pub mod reduction;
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
    /// Binders in scope at the definition site, distinct from formal arguments.
    pub captures: Vec<String>,
    /// Cumulative parameter counts. [] is a value, [0] a nullary function.
    pub group_ends: Vec<usize>,
    pub requires: Vec<Judgment>,
    pub params: Vec<String>,
    pub body: Ty,
}
impl Definition {
    pub fn new(params: Vec<String>, body: Ty, requires: Vec<Judgment>) -> Self {
        let group_ends = (!params.is_empty())
            .then_some(params.len())
            .into_iter()
            .collect();
        Self {
            captures: vec![],
            group_ends,
            params,
            body,
            requires,
        }
    }

    pub fn groups(&self) -> impl Iterator<Item = &[String]> {
        self.group_ends.iter().scan(0, |start, &end| {
            let group = &self.params[*start..end];
            *start = end;
            Some(group)
        })
    }
}
impl From<Ty> for Definition {
    fn from(body: Ty) -> Self {
        Self::new(vec![], body, vec![])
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
    /// An instance of a parameterized package.
    Generic(String, Vec<Ty>),
    Tuple(Vec<Ty>),
    TupleRef(Vec<Ty>),
    ScalarRef(Box<Ty>),
    Storage(Box<Ty>),
    Context(Box<Ty>, Box<Ty>),
    /// External argument convention. Never a storage type or implicit subtype.
    Interpolated,
    Intersection(Vec<Ty>),
    Constraint(Box<Ty>, String),
    Array(Box<Ty>),
    Hash(Box<Ty>),
    Record(Fields),
    Open(Fields, String),
    /// Only legal as a predicate argument or a substitution.
    EffectSet(Effects),
    Apply(String, Vec<Ty>),
    Static(Box<Static>),
    Union(Vec<Ty>),
    Fn(Box<Sig>),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Static {
    Constant(reduction::Value),
    Predicate {
        domain: Ty,
        body: String,
        ordinary_arithmetic: bool,
    },
    Proposition(Vec<Judgment>),
    Kind(String, String),
    Evidence(Vec<Judgment>),
    ProofFunction(Ty),
    Dictionary(Ty),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Judgment {
    Or(Vec<Vec<Judgment>>),
    Implies(Vec<Judgment>, Vec<Judgment>),
    Decision(String, String, String),
    Condition(String),
    Equal(Ty, Ty),
    Disjoint(Ty, Ty),
    Subtype(Ty, Ty),
    Predicate(String, Vec<Ty>),
    Effects(Option<Effects>, Option<Effects>),
}
impl Judgment {
    pub fn subst(&self, m: &Bindings) -> Self {
        self.subst_in(
            m,
            &mut instantiate::Substitution::new(&mut reduction::Budget::new()),
        )
    }

    fn subst_in(&self, m: &Bindings, state: &mut instantiate::Substitution<'_>) -> Self {
        match self {
            Self::Decision(..) => self.clone(),
            Self::Or(arms) => Self::Or(
                arms.iter()
                    .map(|xs| xs.iter().map(|g| g.subst_in(m, state)).collect())
                    .collect(),
            ),
            Self::Implies(a, b) => Self::Implies(
                a.iter().map(|g| g.subst_in(m, state)).collect(),
                b.iter().map(|g| g.subst_in(m, state)).collect(),
            ),
            Self::Effects(a, b) => Self::Effects(
                a.as_ref().and_then(|s| s.subst(m)),
                b.as_ref().and_then(|s| s.subst(m)),
            ),
            Self::Condition(c) => Self::Condition(c.clone()),
            Self::Equal(a, b) => Self::Equal(a.subst_in(m, state), b.subst_in(m, state)),
            Self::Disjoint(a, b) => Self::Disjoint(a.subst_in(m, state), b.subst_in(m, state)),
            Self::Subtype(a, b) => Self::Subtype(a.subst_in(m, state), b.subst_in(m, state)),
            Self::Predicate(n, ts) => {
                Self::Predicate(n.clone(), ts.iter().map(|t| t.subst_in(m, state)).collect())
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
/// Storage shape independent of any runtime spelling. Opaque and nominal
/// types have no statically established representation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Representation {
    Plain,
    Array,
    Hash,
    Scalar,
    Code,
}

impl Ty {
    pub fn class_name(&self) -> Option<&str> {
        match self {
            Object(name) | Generic(name, _) => Some(name),
            _ => None,
        }
    }
    pub fn representation(&self) -> Option<Representation> {
        match self {
            Array(_) | TupleRef(_) => Some(Representation::Array),
            Hash(_) | Record(_) | Open(..) => Some(Representation::Hash),
            ScalarRef(_) => Some(Representation::Scalar),
            Fn(_) => Some(Representation::Code),
            Int | Num | Str | Bool | Undef => Some(Representation::Plain),
            _ => None,
        }
    }

    pub fn is_reference(&self) -> bool {
        self.representation()
            .is_some_and(|shape| shape != Representation::Plain)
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
            Int | Num | Str | Bool | Generic(..) | Object(_) | Array(_) | Hash(_) | Record(_)
            | Open(..) | TupleRef(_) | ScalarRef(_) | Fn(_) => true,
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
        self.any_component(&|t| *t == Unknown)
    }

    pub fn mentions(&self, name: &str) -> bool {
        self.any_component(&|t| matches!(t, Var(n) if n == name))
    }

    // Rigid variables are valid contracts, but a negative equality test
    // involving one may change after substitution.
    fn symbolic(&self) -> bool {
        self.any_component(&|t| match t {
            Var(_) | Apply(..) | Open(..) => true,
            Fn(sig) => sig
                .effects
                .as_ref()
                .is_some_and(|e| !e.vars.is_empty() || e.has_products()),
            _ => false,
        })
    }

    fn any_component(&self, test: &impl std::ops::Fn(&Ty) -> bool) -> bool {
        let child = |t: &Ty| t.any_component(test);
        test(self)
            || match self {
                Context(s, l) => child(s) || child(l),
                Storage(t) | ScalarRef(t) | Constraint(t, _) | Array(t) | Hash(t) => child(t),
                Generic(_, ts)
                | Apply(_, ts)
                | Intersection(ts)
                | Tuple(ts)
                | TupleRef(ts)
                | Union(ts) => ts.iter().any(child),
                Open(fs, _) | Record(fs) => fs.values().any(|(t, _)| child(t)),
                Fn(s) => s.args.iter().any(child) || child(&s.ret),
                _ => false,
            }
    }
}

/// Value selected by scalar or list context.
pub fn contexts(scalar: Ty, list: Ty) -> Ty {
    Ty::Context(Box::new(scalar), Box::new(list))
}

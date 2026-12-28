//! Instantiation uses a fresh substitution for each call.
use super::*;
use crate::reduction::{Budget, Function, Value as Operand};

/// Inference may retain Unknown after a failed substitution. A static
/// definition must surface that failure before a surrounding test can use it.
pub(crate) struct Substitution<'a> {
    budget: &'a mut Budget,
    error: Option<String>,
}

impl<'a> Substitution<'a> {
    pub(crate) fn new(budget: &'a mut Budget) -> Self {
        Self {
            budget,
            error: None,
        }
    }

    fn apply(&mut self, f: &Function, args: Vec<Operand>) -> Ty {
        if self.error.is_some() {
            return Unknown;
        }
        match self.budget.call(f, args) {
            Ok(Operand::Type(t)) => t,
            result => {
                self.error = Some(result.err().unwrap_or_else(|| "expected a type".into()));
                Unknown
            }
        }
    }
}

impl Ty {
    pub fn bind(&self, actual: &Self, map: &mut Bindings) {
        match (self, actual) {
            (Apply(key, args), _) => {
                let params = (0..args.len()).map(|i| format!("P{i}")).collect::<Vec<_>>();
                let vars = params.iter().cloned().map(Var).collect::<Vec<_>>();
                let (body, values) = match actual {
                    Array(t) if vars.len() == 1 => (vars[0].clone().array(), vec![t.as_ref()]),
                    Hash(t) if vars.len() == 1 => {
                        (Hash(Box::new(vars[0].clone())), vec![t.as_ref()])
                    }
                    ScalarRef(t) if vars.len() == 1 => {
                        (ScalarRef(Box::new(vars[0].clone())), vec![t.as_ref()])
                    }
                    TupleRef(ts) if vars.len() == ts.len() => (TupleRef(vars), ts.iter().collect()),
                    Generic(n, ts) if ts.len() == vars.len() => {
                        (Generic(n.clone(), vars), ts.iter().collect())
                    }
                    _ => return,
                };
                map.entry(key.clone()).or_insert_with(|| {
                    let def = Definition::new(params, body, vec![]);
                    Function::structural(def)
                        .map_or(Unknown, |f| Ty::constant(Operand::Function(f)))
                });
                for (arg, v) in args.iter().zip(values) {
                    arg.bind(v, map)
                }
            }
            (Var(v), _) if *actual != Unknown => {
                map.entry(v.clone()).or_insert_with(|| actual.clone());
            }
            (Tuple(xs), Tuple(ys)) | (TupleRef(xs), TupleRef(ys)) => {
                for (a, b) in xs.iter().zip(ys) {
                    a.bind(b, map)
                }
            }
            (Constraint(a, _), Constraint(b, _))
            | (ScalarRef(a), ScalarRef(b))
            | (Array(a), Array(b))
            | (Hash(a), Hash(b)) => a.bind(b, map),
            (Generic(n, xs), Generic(m, ys)) if n == m => {
                for (x, y) in xs.iter().zip(ys) {
                    x.bind(y, map)
                }
            }
            (Open(a, _) | Record(a), Open(b, _) | Record(b)) => {
                if let Open(_, r) = self {
                    let rest = b
                        .iter()
                        .filter(|(k, _)| !a.contains_key(*k))
                        .map(|(k, t)| (k.clone(), t.clone()))
                        .collect();
                    let tail = if let Open(_, name) = actual {
                        Open(rest, name.clone())
                    } else {
                        Record(rest)
                    };
                    let row = map.entry(format!("..{r}")).or_insert_with(|| tail.clone());
                    if *row != tail {
                        *row = Unknown
                    }
                }
                for (k, (t, _)) in a {
                    if let Some((u, _)) = b.get(k) {
                        t.bind(u, map)
                    }
                }
            }
            (Union(xs), Union(ys)) if xs.iter().all(|x| x.class_name().is_some()) => {
                for x in xs {
                    for y in ys.iter().filter(|y| y.class_name() == x.class_name()) {
                        x.bind(y, map)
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
                if let Some(e) = &a.effects {
                    e.bind(b.effects.as_ref(), map);
                }
                for (x, y) in a.args.iter().zip(&b.args) {
                    x.bind(y, map)
                }
                a.ret.bind(&b.ret, map)
            }
            _ => {}
        }
    }
    /// Identity substitution for a binder that stays in scope.
    pub fn rigid(name: &str) -> Self {
        if let Some(v) = name.strip_prefix('!') {
            EffectSet(Effects::variable(v.into()))
        } else if let Some(v) = name.strip_prefix("..") {
            Open(Fields::new(), v.into())
        } else {
            Var(name.into())
        }
    }

    pub fn subst(&self, map: &Bindings) -> Self {
        self.subst_in(map, &mut Substitution::new(&mut Budget::new()))
    }

    pub(crate) fn subst_in(&self, map: &Bindings, state: &mut Substitution<'_>) -> Self {
        match self {
            Apply(name, args) => {
                if matches!(map.get(name), Some(Var(v)) if v == name) {
                    return Apply(
                        name.clone(),
                        args.iter().map(|t| t.subst_in(map, state)).collect(),
                    );
                }
                let Some(Operand::Function(f)) = map.get(name).and_then(Ty::as_constant) else {
                    return Unknown;
                };
                let args = args
                    .iter()
                    .map(|t| Operand::Type(t.subst_in(map, state)))
                    .collect();
                state.apply(f, args)
            }
            EffectSet(es) => es.subst(map).map_or(Unknown, EffectSet),
            Open(fs, r) => {
                let mut fields: Fields = fs
                    .iter()
                    .map(|(k, (t, opt))| (k.clone(), (t.subst_in(map, state), *opt)))
                    .collect();
                let Some(rest) = map.get(&format!("..{r}")) else {
                    return Unknown;
                };
                let (Record(extra) | Open(extra, _)) = rest else {
                    return Unknown;
                };
                for (name, field) in extra {
                    if fields.insert(name.clone(), field.clone()).is_some() {
                        return Unknown;
                    }
                }
                if let Open(_, v) = rest {
                    Open(fields, v.clone())
                } else {
                    Record(fields)
                }
            }
            Var(v) => map.get(v).cloned().unwrap_or(Unknown),
            Generic(n, args) => Generic(
                n.clone(),
                args.iter().map(|arg| arg.subst_in(map, state)).collect(),
            ),
            Tuple(ts) => Tuple(ts.iter().map(|t| t.subst_in(map, state)).collect()),
            TupleRef(ts) => TupleRef(ts.iter().map(|t| t.subst_in(map, state)).collect()),
            Intersection(xs) => xs
                .iter()
                .map(|t| t.subst_in(map, state))
                .fold(Any, Ty::meet),
            Context(s, l) => Context(
                Box::new(s.subst_in(map, state)),
                Box::new(l.subst_in(map, state)),
            ),
            Storage(t) => Storage(Box::new(t.subst_in(map, state))),
            ScalarRef(t) => ScalarRef(Box::new(t.subst_in(map, state))),
            Constraint(t, p) => Constraint(Box::new(t.subst_in(map, state)), p.clone()),
            Array(t) => t.subst_in(map, state).array(),
            Hash(t) => Hash(Box::new(t.subst_in(map, state))),
            Union(xs) => xs
                .iter()
                .map(|x| x.subst_in(map, state))
                .fold(Never, Self::join),
            Record(fs) => Record(
                fs.iter()
                    .map(|(k, (t, o))| (k.clone(), (t.subst_in(map, state), *o)))
                    .collect(),
            ),
            Fn(s) if !s.vars.is_empty() => {
                let mut local = map.clone();
                for name in &s.vars {
                    local.insert(name.clone(), Self::rigid(name));
                }
                let mut nested = s.subst_in(&local, state);
                nested.vars = s.vars.clone();
                Fn(Box::new(nested))
            }
            Fn(s) => Fn(Box::new(s.subst_in(map, state))),
            _ => self.clone(),
        }
    }
}
impl Sig {
    pub fn subst(&self, m: &Bindings) -> Self {
        self.subst_in(m, &mut Substitution::new(&mut Budget::new()))
    }

    pub(crate) fn subst_in(&self, m: &Bindings, state: &mut Substitution<'_>) -> Self {
        Self {
            implicit_args: self.implicit_args,
            requires: self.requires.iter().map(|j| j.subst_in(m, state)).collect(),
            vars: vec![],
            args: self.args.iter().map(|t| t.subst_in(m, state)).collect(),
            ret: self.ret.subst_in(m, state),
            effects: self.effects.as_ref().and_then(|es| es.subst(m)),
        }
    }
}

impl Ty {
    pub fn mentions(&self, name: &str) -> bool {
        match self {
            Var(n) => n == name,
            Context(s, l) => s.mentions(name) || l.mentions(name),
            Storage(t) | ScalarRef(t) | Constraint(t, _) | Array(t) | Hash(t) => t.mentions(name),
            Fn(sig) => sig.args.iter().any(|t| t.mentions(name)) || sig.ret.mentions(name),
            Generic(_, args) => args.iter().any(|t| t.mentions(name)),
            Apply(_, ts) | Intersection(ts) | Tuple(ts) | TupleRef(ts) | Union(ts) => {
                ts.iter().any(|t| t.mentions(name))
            }
            Open(fs, _) | Record(fs) => fs.values().any(|(t, _)| t.mentions(name)),
            _ => false,
        }
    }
}

// Bound expansion before cloning actual arguments. A short chain of aliases
// that repeats a parameter twice at each step can otherwise grow exponentially.
impl Definition {
    /// Start each application in its defining environment, including when
    /// the function is passed through another abstraction.
    pub fn lexical_bindings(&self) -> Bindings {
        self.captures
            .iter()
            .map(|v| (v.clone(), Ty::rigid(v)))
            .collect()
    }

    pub fn instantiate(&self, map: &Bindings) -> Result<Ty, String> {
        self.instantiate_in(map, &mut Budget::new())
    }

    pub(crate) fn instantiate_in(&self, map: &Bindings, budget: &mut Budget) -> Result<Ty, String> {
        let mut remaining = Ty::BUDGET;
        if !self.body.fits(map, 0, &mut remaining) {
            return Err("type expansion limit".into());
        }
        let mut state = Substitution::new(budget);
        let ty = self.body.subst_in(map, &mut state);
        if let Some(error) = state.error {
            return Err(error);
        }
        if !ty.within_budget() {
            return Err("type expansion limit".into());
        }
        Ok(ty)
    }
}

impl Ty {
    /// Check a virtual tuple before allocating copies of repeated elements.
    pub fn tuple_fits<'a>(mut items: impl Iterator<Item = &'a Ty>) -> bool {
        let mut remaining = Self::BUDGET - 1;
        let map = Bindings::new();
        items.all(|item| item.fits(&map, 1, &mut remaining))
    }
    const BUDGET: usize = 16384;
    pub fn within_budget(&self) -> bool {
        let mut remaining = Self::BUDGET;
        self.fits(&Bindings::new(), 0, &mut remaining)
    }
    fn fits(&self, map: &Bindings, depth: u8, remaining: &mut usize) -> bool {
        if *remaining == 0 || depth >= 96 {
            return false;
        }
        *remaining -= 1;
        let mut child = |t: &Ty| t.fits(map, depth + 1, remaining);
        match self {
            Context(s, l) => child(s) && child(l),
            Var(n) => map
                .get(n)
                .is_none_or(|t| t.fits(&Bindings::new(), depth, remaining)),
            Storage(t) | ScalarRef(t) | Constraint(t, _) | Array(t) | Hash(t) => child(t),
            Fn(sig) => sig.args.iter().all(&mut child) && child(&sig.ret),
            Generic(_, args) => args.iter().all(child),
            Apply(_, ts) | Intersection(ts) | Tuple(ts) | TupleRef(ts) | Union(ts) => {
                ts.iter().all(child)
            }
            Open(fs, _) | Record(fs) => fs.values().all(|(t, _)| child(t)),
            _ => true,
        }
    }
}

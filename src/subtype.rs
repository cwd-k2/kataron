//! One structural inclusion relation for assignment, bounds and explicit goals.
//! The optional trace keeps only successful premises, including the selected
//! branch of a union. A project predicate cannot install an inclusion edge.
use crate::{
    rules::{Step, Term},
    types::{
        Judgment, Ty,
        Ty::*,
        Verdict::{self, *},
    },
};

pub(crate) fn check(
    from: &Ty,
    to: &Ty,
    given: &[Judgment],
    trace: Option<&mut Vec<Step>>,
) -> Verdict {
    let mut solver = Solver {
        trace,
        fuel: 16_384,
        active: vec![false; given.len()],
    };
    solver.derive(from, to, given, 0)
}

struct Solver<'a> {
    trace: Option<&'a mut Vec<Step>>,
    active: Vec<bool>,
    fuel: usize,
}
impl Solver<'_> {
    fn len(&self) -> usize {
        self.trace.as_ref().map_or(0, |s| s.len())
    }
    fn step(&mut self, a: &Ty, b: &Ty, rule: &str, premises: Vec<usize>) {
        if let Some(steps) = &mut self.trace {
            steps.push(Step {
                judgment: vec![
                    "IsSubtype".into(),
                    Term::Atom(a.to_string()),
                    Term::Atom(b.to_string()),
                ],
                rule: Some(rule.into()),
                premises,
            });
        }
    }
    fn derive(&mut self, a: &Ty, b: &Ty, given: &[Judgment], depth: usize) -> Verdict {
        if depth >= 128 || self.fuel == 0 {
            return Unchecked;
        }
        self.fuel -= 1;
        let start = self.len();
        let mut premises = vec![];
        let mut premise = |solver: &mut Self, x: &Ty, y: &Ty| {
            let result = solver.derive(x, y, given, depth + 1);
            if result == Ok && solver.trace.is_some() {
                premises.push(solver.len() - 1);
            }
            result
        };
        let (rule, result) = match (a, b) {
            (Never, _) => ("bottom", Ok),
            (_, Any) => ("top", Ok),
            (Unknown, _) | (_, Unknown) => return Unchecked,
            _ if a == b => ("identity", Ok),
            // A package tells us which methods can be dispatched, but
            // carries no proof for or against a particular reference layout.
            (
                Object(_),
                Record(_) | Open(..) | Hash(_) | Array(_) | TupleRef(_) | ScalarRef(_) | Fn(_),
            ) => return Unchecked,
            (Int, Num) => ("integer", Ok),
            (_, Intersection(ts)) => (
                "intersection introduction",
                ts.iter().fold(Ok, |v, t| v.and(premise(self, a, t))),
            ),
            (Intersection(ts), _) => {
                let mut best = Error;
                for t in ts {
                    match premise(self, t, b) {
                        Ok => {
                            best = Ok;
                            break;
                        }
                        Unchecked => best = Unchecked,
                        _ => {}
                    }
                }
                ("intersection elimination", best)
            }
            (Union(ts), _) => (
                "union elimination",
                ts.iter().fold(Ok, |v, t| v.and(premise(self, t, b))),
            ),
            (_, Union(ts)) => {
                let mut best = Error;
                for t in ts {
                    match premise(self, a, t) {
                        Ok => {
                            best = Ok;
                            break;
                        }
                        Unchecked => best = Unchecked,
                        Error => {}
                    }
                }
                ("union introduction", best)
            }
            (Tuple(xs), Tuple(ys)) | (TupleRef(xs), TupleRef(ys)) if xs.len() == ys.len() => (
                "tuple",
                xs.iter().zip(ys).fold(Ok, |v, (x, y)| {
                    let item = premise(self, x, y);
                    v.and(if matches!(a, TupleRef(_)) {
                        item.and(premise(self, y, x))
                    } else {
                        item
                    })
                }),
            ),
            (Constraint(base, _), _) => ("refinement", premise(self, base, b)),
            (ScalarRef(x), ScalarRef(y)) | (Array(x), Array(y)) | (Hash(x), Hash(y)) => {
                ("invariance", premise(self, x, y).and(premise(self, y, x)))
            }
            (Data(n, xs), Data(m, ys)) if n == m && xs.len() == ys.len() => (
                "variant",
                xs.iter().zip(ys).fold(Ok, |v, (x, y)| {
                    v.and(match (x, y) {
                        (None, _) => Ok,
                        (Some(x), Some(y)) => premise(self, x, y).and(premise(self, y, x)),
                        _ => Error,
                    })
                }),
            ),
            (Open(_, r), Open(_, s)) if r != s => ("row mismatch", Error),
            (Open(xs, _), Open(ys, _)) | (Open(xs, _) | Record(xs), Record(ys)) => (
                "record",
                ys.iter().fold(Ok, |v, (key, (y, optional))| {
                    v.and(match xs.get(key) {
                        Some((x, o)) if o == optional => {
                            premise(self, x, y).and(premise(self, y, x))
                        }
                        None if *optional => Unchecked,
                        _ => Error,
                    })
                }),
            ),
            (Fn(x), Fn(y)) if x.args.len() == y.args.len() && x.requires == y.requires => {
                let mut v = premise(self, &x.ret, &y.ret);
                for (arg, expected) in x.args.iter().zip(&y.args) {
                    v = v.and(premise(self, expected, arg));
                }
                if let Some(max) = &y.effects {
                    if let Some(got) = &x.effects {
                        if let Some(mut proof) = got.inclusion(max, given) {
                            if let Some(trace) = &mut self.trace {
                                let offset = trace.len();
                                for step in &mut proof {
                                    for i in &mut step.premises {
                                        *i += offset;
                                    }
                                }
                                trace.extend(proof);
                                premises.push(trace.len() - 1);
                            }
                        } else {
                            v = Error;
                        }
                    } else {
                        v = v.and(Unchecked);
                    }
                }
                ("function", v)
            }
            _ => ("mismatch", Error),
        };
        if result == Ok {
            self.step(a, b, rule, premises);
            return Ok;
        }
        if let Some(steps) = &mut self.trace {
            steps.truncate(start);
        }
        // Bounds are lexical. A visited edge cannot justify its own premise.
        if matches!(a, Var(_)) {
            for (i, j) in given.iter().enumerate() {
                let Judgment::Subtype(x, upper) = j else {
                    continue;
                };
                if self.active[i] || x != a {
                    continue;
                }
                self.step(x, upper, "assumption", vec![]);
                if upper == b {
                    return Ok;
                }
                self.active[i] = true;
                let ok = self.derive(upper, b, given, depth + 1) == Ok;
                self.active[i] = false;
                if ok {
                    if self.trace.is_some() {
                        self.step(a, b, "transitivity", vec![start, self.len() - 1]);
                    }
                    return Ok;
                }
                if let Some(steps) = &mut self.trace {
                    steps.truncate(start);
                }
            }
        }
        result
    }
}

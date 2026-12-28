//! Compile observation selectors once. A result computation cannot inspect
//! source expressions, a guard cannot ask for another evaluation.
use super::*;
use crate::syntax::literal_rules::Words;

#[derive(Clone)]
enum Shape {
    Exact(Ty),
    Object,
    Reference,
    Code,
}
impl Shape {
    fn matches(&self, t: &Ty) -> bool {
        match self {
            Self::Exact(x) => x == t,
            Self::Object => matches!(t, Ty::Object(_)),
            Self::Code => matches!(t, Ty::Fn(_)),
            Self::Reference => matches!(
                t,
                Ty::Fn(_)
                    | Ty::Array(_)
                    | Ty::TupleRef(_)
                    | Ty::ScalarRef(_)
                    | Ty::Record(_)
                    | Ty::Open(..)
                    | Ty::Hash(_)
            ),
        }
    }
}

#[derive(Clone, Copy)]
enum Selection {
    Is,
    All,
    Union,
    Defined,
    Peer,
    PeerDefined,
}
#[derive(Clone, Copy)]
pub(crate) enum Evidence {
    NumericText,
    PostIncrement,
    Counter,
    Comparison,
    LeftZero,
    Literal,
    CodeLiteral,
    PairedIdentity,
}
#[derive(Clone)]
enum Observation {
    Shape(Selection, Arc<[Shape]>),
    Site(Evidence),
    Right,
}
impl Observation {
    fn parse(arg: &str) -> Result<(Kind, Self), String> {
        let obs = match arg {
            "right" => Self::Right,
            "numeric_text" => Self::Site(Evidence::NumericText),
            "postinc" => Self::Site(Evidence::PostIncrement),
            "counter" => Self::Site(Evidence::Counter),
            "comparison" => Self::Site(Evidence::Comparison),
            "left_zero" => Self::Site(Evidence::LeftZero),
            "literal" => Self::Site(Evidence::Literal),
            "code_literal" => Self::Site(Evidence::CodeLiteral),
            "paired_identity" => Self::Site(Evidence::PairedIdentity),
            _ => {
                let (mode, shapes) = arg
                    .split_once(':')
                    .ok_or_else(|| format!("unknown operand observation {arg}"))?;
                let selection = match mode {
                    "is" => Selection::Is,
                    "all" => Selection::All,
                    "union" => Selection::Union,
                    "defined" => Selection::Defined,
                    "peer" => Selection::Peer,
                    "peer_defined" => Selection::PeerDefined,
                    _ => return Err(format!("invalid shape selection {mode}")),
                };
                let shapes = shapes
                    .split('|')
                    .map(|s| {
                        Ok(match s {
                            "object" => Shape::Object,
                            "reference" => Shape::Reference,
                            "code" => Shape::Code,
                            _ => Shape::Exact(signature::value(s, &Names::new())?),
                        })
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                Self::Shape(selection, shapes.into())
            }
        };
        Ok((Kind::Bool, obs))
    }
}

pub(crate) struct Constraint<'a> {
    pub expected: Ty,
    pub label: &'a str,
    accept: Application<Observation>,
    infer: Application<Observation>,
}
impl Constraint<'_> {
    pub(crate) fn decide(
        &self,
        types: [&Ty; 2],
        index: usize,
        mut observe: impl FnMut(Evidence) -> bool,
    ) -> Result<bool, String> {
        let t = types[index];
        let peer = types[1 - index];
        let f = if *t == Ty::Unknown {
            &self.infer
        } else {
            &self.accept
        };
        let decision = f
            .try_run(|obs| {
                Some(Value::Bool(match obs {
                    Observation::Right => index == 1,
                    Observation::Site(key) => observe(key),
                    Observation::Shape(selection, shapes) => {
                        let test = |ty: &Ty| shapes.iter().any(|shape| shape.matches(ty));
                        match selection {
                            Selection::Is => test(t),
                            Selection::Peer => test(peer),
                            Selection::Defined => test(&t.defined()),
                            Selection::PeerDefined => test(&peer.defined()),
                            Selection::All | Selection::Union => match t {
                                Ty::Union(arms) => arms.iter().all(test),
                                _ => matches!(selection, Selection::All) && test(t),
                            },
                        }
                    }
                }))
            })
            .ok_or("missing operand observation")??;
        let Value::Bool(flag) = decision else {
            return Err("expected operand decision".into());
        };
        Ok(flag)
    }
}

impl<'a> Policy<'a> {
    pub(in crate::stdlib) fn constraint(
        &mut self,
        id: &'a str,
        expected: &str,
        label: &'a str,
        body: &[Words],
    ) -> Result<(), String> {
        let [accept, infer] = body else {
            return Err("expected acceptance and inference predicates".into());
        };
        let bind = |tag: &str, row: &[&str]| {
            let [key, name, args @ ..] = row else {
                return Err(format!("missing {tag} predicate"));
            };
            if *key != tag {
                return Err(format!("expected {tag} predicate"));
            }
            Application::bind(name, args, Kind::Bool, Observation::parse)
        };
        if id == "any" || !source::identifier(id) || self.constraints.contains_key(id) {
            return Err(format!("invalid or duplicate constraint {id}"));
        }
        let constraint = Constraint {
            expected: signature::value(expected, &Names::new())?,
            label,
            accept: bind("accept", accept)?,
            infer: bind("infer", infer)?,
        };
        self.constraints.insert(id, Arc::new(constraint));
        Ok(())
    }
}

#[derive(Clone)]
enum Input {
    Type,
    Subtype(Arc<Ty>, bool),
    Exact(Arc<Ty>),
    Parameter,
    Stable,
}
type Projection = Application<(Input, usize)>;
enum Output {
    Fixed(Ty),
    Input(usize),
    Apply(Projection),
}
pub(crate) struct Operator<'a> {
    pub constraint: Option<Arc<Constraint<'a>>>,
    pub literal_case: bool,
    pub probe_slot: bool,
    distribute: bool,
    when: Option<Projection>,
    output: Output,
}
impl<'a> Operator<'a> {
    pub(super) fn register(
        table: &mut BTreeMap<&'a str, Arc<Self>>,
        ops: &[&'a str],
        body: &[Words],
        arity: usize,
        constraint: Option<Arc<Constraint<'a>>>,
    ) -> Result<(), String> {
        let index = |s: &str| {
            s.parse::<usize>()
                .ok()
                .filter(|i| (1..=arity).contains(i))
                .map(|i| i - 1)
                .ok_or_else(|| format!("invalid operand {s}"))
        };
        let bind = |name: &str, args: &[&str], kind| {
            Application::bind(name, args, kind, |arg| {
                let (key, rest) = arg.split_once(':').ok_or("missing operand")?;
                let (pos, ty) = rest
                    .split_once(':')
                    .map_or((rest, None), |(n, t)| (n, Some(t)));
                let parse = |s| signature::value(s, &Names::new()).map(Arc::new);
                let input = match (key, ty) {
                    ("type", None) => Input::Type,
                    ("parameter", None) => Input::Parameter,
                    ("stable", None) => Input::Stable,
                    ("exact", Some(t)) => Input::Exact(parse(t)?),
                    ("subtype" | "defined_subtype", Some(t)) => {
                        Input::Subtype(parse(t)?, key == "defined_subtype")
                    }
                    _ => return Err(format!("invalid input {arg}")),
                };
                Ok((
                    if matches!(input, Input::Type) {
                        Kind::Type
                    } else {
                        Kind::Bool
                    },
                    (input, index(pos)?),
                ))
            })
        };
        let (result, options) = body.split_last().ok_or("missing operator result")?;
        let output = match result.as_slice() {
            ["fixed", ty] => Output::Fixed(signature::value(ty, &Names::new())?),
            ["input", pos] => Output::Input(index(pos)?),
            ["apply", name, args @ ..] => Output::Apply(bind(name, args, Kind::Type)?),
            _ => return Err(format!("invalid operator result {result:?}")),
        };
        let mut spec = Self {
            constraint,
            literal_case: false,
            probe_slot: false,
            distribute: false,
            when: None,
            output,
        };
        for option in options {
            match option.as_slice() {
                ["literal_case"] if arity == 2 && !spec.literal_case => spec.literal_case = true,
                ["probe_slot"] if arity == 1 && !spec.probe_slot => spec.probe_slot = true,
                ["distribute"] if arity == 1 && !spec.distribute => spec.distribute = true,
                ["when", name, args @ ..] if spec.when.is_none() => {
                    spec.when = Some(bind(name, args, Kind::Bool)?)
                }
                _ => return Err(format!("invalid operator option {option:?}")),
            }
        }
        let shared = Arc::new(spec);
        for &op in ops {
            if op.is_empty() || table.insert(op, shared.clone()).is_some() {
                return Err(format!("invalid or duplicate operator {op}"));
            }
        }
        Ok(())
    }
    pub(crate) fn result(&self, inputs: &[Ty], given: &[Judgment]) -> Ty {
        if self.distribute
            && let [Ty::Union(arms)] = inputs
        {
            return arms
                .iter()
                .map(|arm| self.result(std::slice::from_ref(arm), given))
                .fold(Ty::Never, Ty::join);
        }
        let run = |call: &Projection| {
            call.try_run(|(obs, i)| {
                let t = inputs.get(i)?;
                Some(match obs {
                    Input::Type => Value::Type(t.clone()),
                    Input::Parameter => Value::Bool(matches!(t, Ty::Constraint(..) | Ty::Var(_))),
                    Input::Stable => Value::Bool(t.defined() == *t),
                    Input::Exact(want) => Value::Bool(*t == *want),
                    Input::Subtype(want, defined) => {
                        let value;
                        let actual = if defined {
                            value = t.defined();
                            &value
                        } else {
                            t
                        };
                        Value::Bool(
                            crate::subtype::check(actual, &want, given, None) == Verdict::Ok,
                        )
                    }
                })
            })
            .and_then(Result::ok)
        };
        if self
            .when
            .as_ref()
            .is_some_and(|f| !matches!(run(f), Some(Value::Bool(true))))
        {
            return Ty::Unknown;
        }
        match &self.output {
            Output::Input(i) => inputs[*i].clone(),
            Output::Fixed(t) => t.clone(),
            Output::Apply(f) => run(f).and_then(|v| v.ty().ok()).unwrap_or(Ty::Unknown),
        }
    }
}

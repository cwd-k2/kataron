//! Manifest-local type programs use the same pure evaluator as the standard
//! library. Their definitions never enter the logical database.
use super::{Manifest, Program, Result, Term, calls::decode};
use crate::{
    typeops::{self, Definition, Kind, Operators, Value},
    types::{Names, Ty},
};

pub(crate) fn bundled_operators(source: &str) -> Result<Operators> {
    let manifest: Manifest = serde_json::from_str(source).map_err(|e| e.to_string())?;
    if manifest.version != 2 || !manifest.goals.is_empty() {
        return Err("invalid operator manifest".into());
    }
    let mut definitions = Program::new();
    for c in manifest.rules {
        c.validate()?;
        if definitions.insert(c.name.clone(), c).is_some() {
            return Err("duplicate operator clause".into());
        }
    }
    link(&definitions, Operators::new())
}

pub(super) fn link(program: &Program, scope: Operators) -> Result<Operators> {
    let mut definitions = Vec::new();
    for c in program.values() {
        definitions.push(Definition {
            head: c.head.iter().map(Term::text).collect::<Result<_>>()?,
            body: c
                .body
                .iter()
                .map(|r| r.iter().map(Term::text).collect::<Result<Vec<_>>>())
                .collect::<Result<_>>()?,
        });
    }
    typeops::link(definitions, scope)
}

struct Application<'a> {
    function: &'a typeops::Function,
    args: &'a [Term],
}

fn application<'a>(scope: &'a Operators, t: &'a Term) -> Result<Option<Application<'a>>> {
    let Term::List(items) = t else {
        return Ok(None);
    };
    if !matches!(items.first(), Some(Term::Atom(tag)) if tag == "apply") {
        return Ok(None);
    }
    let [_, name, args @ ..] = items.as_slice() else {
        return Err("missing type operator".into());
    };
    let name = name.text()?;
    let function = scope
        .get(name)
        .ok_or_else(|| format!("unknown type operator {name}"))?;
    if function.inputs.len() != args.len() {
        return Err(format!("wrong arity for {name}"));
    }
    if !matches!(function.output, Kind::Seq | Kind::Type) {
        return Err(format!("{name} must return a type or sequence"));
    }
    Ok(Some(Application { function, args }))
}

// Validate direct bindings even if a client never exercises the rule.
// General logic terms are decoded once the premises have been grounded.
pub(super) fn validate_results(scope: &Operators, program: &Program) -> Result<()> {
    for clause in program.values() {
        let [Term::Atom(predicate), t] = clause.head.as_slice() else {
            continue;
        };
        if predicate != "result" {
            continue;
        }
        let Some(call) = application(scope, t)? else {
            continue;
        };
        for (arg, kind) in call.args.iter().zip(&call.function.inputs) {
            if !matches!(arg, Term::Atom(v) if v.starts_with('?')) {
                continue;
            }
            for premise in &clause.body {
                if let [Term::Atom(mode), _, value] = premise.as_slice()
                    && value == arg
                    && matches!(
                        (mode.as_str(), kind),
                        ("literal", Kind::Type | Kind::Seq)
                            | ("integer", Kind::Str | Kind::Type | Kind::Seq)
                            | ("type", Kind::Str | Kind::Int)
                    )
                {
                    return Err(format!("{}: {mode} cannot supply {kind:?}", clause.name));
                }
            }
        }
    }
    Ok(())
}

pub(super) fn result(scope: &Operators, t: &Term, names: &Names) -> Result<Ty> {
    let Some(Application { function: f, args }) = application(scope, t)? else {
        return decode(t, names);
    };
    let mut values = vec![];
    for (arg, kind) in args.iter().zip(&f.inputs) {
        values.push(match kind {
            Kind::Bool => return Err("expected a static boolean".into()),
            Kind::Type => Value::Type(decode(arg, names)?),
            Kind::Int => Value::Int(Some(
                arg.text()?.parse().map_err(|_| "expected integer index")?,
            )),
            Kind::Str => Value::Str(arg.text()?.to_owned()),
            Kind::Seq => match decode(arg, names)? {
                Ty::TupleRef(items) => Value::Seq(Ty::Tuple(items)),
                seq @ (Ty::Tuple(_) | Ty::Array(_)) => Value::Seq(seq),
                _ => return Err("expected sequence".into()),
            },
        });
    }
    f.run(values)?.ty()
}

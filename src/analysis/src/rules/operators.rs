//! Manifest-local type programs use the same pure evaluator as the standard
//! library. Their definitions never enter the logical database.
use super::{Program, Result, Term, calls::decode};
use crate::{
    types::reduction::{Kind, Operators, Value},
    types::{Names, Ty},
};

type Application<'a> = crate::application::Application<'a, &'a Term>;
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
        .or_else(|| crate::prelude::OPERATORS.get(name))
        .ok_or_else(|| format!("unknown type operator {name}"))?;
    if function.inputs.iter().any(|k| {
        matches!(
            k,
            Kind::Bool | Kind::Effect | Kind::Product(_) | Kind::Arrow(_) | Kind::Rule | Kind::Goal
        )
    }) {
        return Err("unsupported observation".into());
    }
    if !matches!(function.output, Kind::Seq | Kind::Type) {
        return Err(format!("{name} must return a type or sequence"));
    }
    Application::new(name, function, args.iter().collect()).map(Some)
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
        for (arg, kind) in call.pairs() {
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
    let Some(call) = application(scope, t)? else {
        return decode(t, names);
    };
    call.run(|arg, kind| {
        Ok(Some(match kind {
            Kind::Effect
            | Kind::Product(_)
            | Kind::Arrow(_)
            | Kind::Rule
            | Kind::Goal
            | Kind::Bool => {
                return Err("unsupported observation".into());
            }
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
        }))
    })?
    .ok_or("unavailable argument")?
    .ty()
}

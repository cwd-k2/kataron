//! A writable sequence, an ordered numeric prefix and one list tail.
//! Both result functions are linked against exactly those operands.
use super::*;
use crate::types::reduction::Kind::{Int, Seq};

pub(super) fn link(arity: usize, max: Option<usize>, body: &mut &[Words]) -> Result<Edit, String> {
    let mut operands = BTreeMap::new();
    let mut bind = |name: &'static str, kind| {
        if !source::identifier(name) || operands.insert(name, (operands.len(), kind)).is_some() {
            return Err(format!("invalid operand {name}"));
        }
        Ok(())
    };
    let mut defaults = vec![];
    while let Some((row, rest)) = body.split_first() {
        let ["number", index, key, default] = row.as_slice() else {
            break;
        };
        if positive(index)? != defaults.len() + 2 {
            return Err("out of order numeric argument".into());
        }
        bind(key, Int)?;
        defaults.push(match default.parse() {
            Ok(n) => IndexDefault::Literal(n),
            Err(_) => IndexDefault::FromSource(projection::operator(default, &[Seq], Int)?),
        });
        *body = rest;
    }
    let [tail, store, result, rest @ ..] = *body else {
        return Err("incomplete edit".into());
    };
    let ["rest", index, key] = tail.as_slice() else {
        return Err("expected list tail".into());
    };
    if max.is_some() || positive(index)? != arity || arity != defaults.len() + 2 {
        return Err("expected final variadic parameter".into());
    }
    bind("source", Seq)?;
    bind(key, Seq)?;
    let link = |action: &str, row: &Words| {
        let [kind, op, args @ ..] = row.as_slice() else {
            return Err(format!("missing {action} projection"));
        };
        if *kind != action {
            return Err(format!("expected {action}"));
        }
        projection::Application::bind(op, args, Seq, |arg| {
            let (i, kind) = operands
                .get(arg)
                .cloned()
                .ok_or_else(|| format!("unknown operand {arg}"))?;
            Ok((kind, i))
        })
    };
    *body = rest;
    Ok(Edit {
        defaults,
        store: link("store", store)?,
        result: link("yield", result)?,
    })
}

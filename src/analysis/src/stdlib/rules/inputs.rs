//! Evaluation strategy and per-argument read/write capabilities.
use super::*;
use Evaluation as E;

pub(super) fn input(words: &[&'static str], spec: &Builtin) -> Result<Option<E>, String> {
    let min = spec.min;
    use crate::types::reduction::Kind::{Int, Product, Seq, Type};
    let array = |s: &str| s.strip_prefix('@').is_some_and(source::identifier);
    Ok(Some(match words {
        ["text_list"] => E::TextList,
        ["probe", "defined" | "present"] => E::Probe {
            defined: words[1] == "defined",
        },
        ["reference_kind"] => E::ReferenceKind,
        ["measure_text"] => E::MeasureText,
        ["edit_text"] => E::EditText,
        ["label"] => E::Label,
        ["list"] => E::List,
        ["sentinel", key] => E::Sentinel(key),
        ["remove", "front" | "back", local, global, item, remaining]
            if array(local) && array(global) =>
        {
            E::Remove(Removal {
                front: words[1] == "front",
                local,
                global,
                item: projection::operator(item, &[Seq], Type)?,
                remaining: projection::operator(remaining, &[Seq], Seq)?,
            })
        }
        _ if min == 0 => return Ok(None),
        ["insert", "front" | "back", op] => E::Insert {
            combine: projection::operator(op, &[Seq, Seq], Seq)?,
            front: words[1] == "front",
        },
        ["location", op] => E::Location(projection::operator(op, &[Seq], Type)?),
        ["array_edit", op] if spec.max.is_none() && spec.sig.args.len() >= 2 => {
            // Destination, number supplied, numeric prefix, variadic tail.
            let mut inputs = vec![Seq];
            inputs.extend(vec![Int; spec.sig.args.len() - 1]);
            inputs.push(Seq);
            E::Array(projection::operator(op, &inputs, Product(vec![Seq, Seq]))?)
        }
        ["container"] => E::Container,
        ["delete_slot", op] => E::Delete(projection::operator(op, &[Type], Type)?),
        ["inputs", mode @ ("scalar" | "list")] => E::Inputs {
            list: *mode == "list",
        },
        _ => return Ok(None),
    }))
}

// A position may have one input role. All destinations must exist on
// every valid call. A refinement requires a preceding definite write.
pub(super) fn argument(
    inputs: &mut Inputs,
    words: &Words,
    min: usize,
    arity: usize,
) -> Result<bool, String> {
    let [op, index, rest @ ..] = words.as_slice() else {
        return Ok(false);
    };
    if !matches!(
        *op,
        "bare" | "reference" | "class" | "tag" | "instance" | "output" | "when_true"
    ) {
        return Ok(false);
    }
    let i = positive(index)? - 1;
    if i >= arity || i >= min && *op != "class" {
        return Err("unavailable input position".into());
    }
    let free = !inputs.outputs.contains_key(&i)
        && ![inputs.reference, inputs.bare, inputs.class].contains(&Some(i));
    match (*op, rest) {
        ("bare", []) if free && inputs.bare.is_none() => inputs.bare = Some(i),
        ("reference", []) if free && inputs.reference.is_none() => inputs.reference = Some(i),
        ("class", ["current"]) if free && inputs.class.is_none() => inputs.class = Some(i),
        ("tag", [])
            if inputs.reference == Some(i) && inputs.class.is_some() && inputs.tag.is_none() =>
        {
            inputs.tag = Some(i)
        }
        ("instance", []) if inputs.tag == Some(i) && inputs.instance.is_none() => {
            inputs.instance = Some(i)
        }
        ("output", [mode @ ("replace" | "possible"), ty]) if free => {
            inputs.outputs.insert(
                i,
                Output {
                    possible: *mode == "possible",
                    ty: signature::value(ty, &Names::new())?,
                    defined_on_true: false,
                },
            );
        }
        ("when_true", ["defined"]) => {
            let out = inputs.outputs.get_mut(&i).ok_or("no preceding write")?;
            if out.possible || out.defined_on_true {
                return Err("missing definite write or duplicate refinement".into());
            }
            out.defined_on_true = true;
        }
        _ => return Err(format!("invalid input role {words:?}")),
    }
    Ok(true)
}

//! Evaluation strategy and per-argument read/write capabilities.
use super::*;
use Evaluation as E;

pub(super) fn input<'a>(words: &[&'a str], spec: &Builtin) -> Result<Option<E<'a>>, String> {
    let min = spec.min;
    use crate::types::reduction::Kind::{Int, Product, Seq, Type};
    let array = |s: &str| s.strip_prefix('@').is_some_and(source::identifier);
    Ok(Some(match words {
        ["text_list"] => E::TextList,
        ["operand", mode @ ("slot" | "scalar")] if spec.max == Some(1) => E::Operand {
            slot: *mode == "slot",
        },
        ["edit_text"] => E::EditText,
        ["label"] => E::Label,
        ["list"] => E::List,
        ["sentinel", key] => E::Sentinel(key),
        [
            "edit",
            "implicit",
            local,
            global,
            change @ ("advance" | "preserve"),
            project,
            row,
        ] if min == 0
            && spec.max == Some(1)
            && array(local)
            && array(global)
            && !matches!(spec.sig.ret, Ty::Context(..)) =>
        {
            E::Edit(Edit {
                projection: projection::operator(
                    project,
                    &[Seq, Int],
                    Product(vec![Seq, Type, Int]),
                )?,
                inputs: EditInputs::Implicit {
                    local,
                    global,
                    advance: *change == "advance",
                    row: projection::operator(
                        row,
                        &[Seq, Type, Int],
                        Product(vec![Seq, Type, Type, Int]),
                    )?,
                },
            })
        }
        _ if min == 0 => return Ok(None),
        ["edit", mode @ ("head" | "tail" | "range"), op]
            if min == 1 && spec.max.is_none() && spec.sig.args.len() >= 2 =>
        {
            let prefix = spec.sig.args.len() - 2;
            let list = matches!(spec.sig.ret, Ty::Context(..));
            if (*mode == "range") != list || (!list && prefix != 0) {
                return Err("incompatible edit convention".into());
            }
            let mut kinds = vec![Seq, Seq, Int];
            if prefix != 0 {
                kinds.resize(kinds.len() + prefix + 1, Int);
            }
            E::Edit(Edit {
                projection: projection::operator(
                    op,
                    &kinds,
                    Product(vec![Seq, if list { Seq } else { Type }, Int]),
                )?,
                inputs: EditInputs::Variadic {
                    prefix,
                    preserves_prefix: *mode == "tail",
                },
            })
        }
        ["location", op] => E::Location(projection::operator(op, &[Seq], Type)?),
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

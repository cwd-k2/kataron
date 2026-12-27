//! Shared, closed vocabulary for OP/PAD alignment and evidence encoding.
//! Eligibility is only a filter. The runtime must still match the actual OPs.
use super::Op;
use crate::{signature, syntax::literal_rules, types::Ty};
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Clone)]
enum Encoding {
    ReadOnly,
    Emit,
    Result(Ty),
}

struct Entry {
    name: &'static str,
    arity: usize,
    encode: Encoding,
}

#[derive(Default)]
struct Adapter {
    read: BTreeMap<&'static str, Op<'static>>,
    write: BTreeMap<Op<'static>, Entry>,
}

static OPS: LazyLock<Adapter> =
    LazyLock::new(|| link(kataron_models::OPS).expect("invalid OP adapter"));

fn link(source: &'static str) -> Result<Adapter, String> {
    let mut adapter = Adapter::default();
    for clause in literal_rules::collect(source)? {
        let ([kind, name, symbol, mode, aliases @ ..], []) =
            (clause.head.as_slice(), clause.body.as_slice())
        else {
            return Err("invalid adapter clause".into());
        };
        if !crate::source::identifier(name) {
            return Err(format!("invalid opcode {name}"));
        }
        let encode = match *mode {
            "read" => Encoding::ReadOnly,
            "emit" => Encoding::Emit,
            ty => Encoding::Result(signature::value(ty, &Default::default())?),
        };
        let op = |s| match *kind {
            "binary" => Ok(Op::Binary(s)),
            "unary" => Ok(Op::Unary(s)),
            "builtin" => Ok(Op::Builtin(s)),
            _ => Err(format!("invalid operand convention {kind}")),
        };
        let primary = op(symbol)?;
        if adapter.read.insert(name, primary).is_some() {
            return Err(format!("duplicate opcode {name}"));
        }
        let arity = if matches!(primary, Op::Binary(_)) {
            2
        } else {
            1
        };
        for &key in std::iter::once(symbol).chain(aliases) {
            let entry = Entry {
                name,
                arity,
                encode: encode.clone(),
            };
            if key.is_empty() || adapter.write.insert(op(key)?, entry).is_some() {
                return Err(format!("invalid or duplicate operator {key}"));
            }
        }
    }
    Ok(adapter)
}

pub(super) fn decode(name: &str, arity: usize) -> Option<Op<'static>> {
    let op = *OPS.read.get(name)?;
    (OPS.write[&op].arity == arity).then_some(op)
}

pub fn evidence_opcode(op: Op<'_>, arity: usize, result: &Ty) -> Option<&'static str> {
    let entry = OPS.write.get(&op)?;
    if entry.arity != arity {
        return None;
    }
    match &entry.encode {
        Encoding::ReadOnly => None,
        Encoding::Emit => Some(entry.name),
        Encoding::Result(expected) => (expected == result).then_some(entry.name),
    }
}

#[test]
fn read_support_does_not_authorize_proof_emission() {
    assert_eq!(decode("uc", 1), Some(Op::Builtin("uc")));
    assert_eq!(decode("uc", 2), None);
    assert_eq!(evidence_opcode(Op::Builtin("uc"), 1, &Ty::Str), None);
    assert_eq!(evidence_opcode(Op::Binary("+"), 2, &Ty::Int), None);
    assert_eq!(evidence_opcode(Op::Binary("+"), 2, &Ty::Num), Some("add"));
    assert_eq!(evidence_opcode(Op::Call("defined"), 1, &Ty::Bool), None);
}

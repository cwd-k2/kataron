//! Project already resolved contracts to Perl literals. No reparsing of
//! types by the runtime. A predicate is compiled only in an explicit run.
use crate::{
    index::Index,
    types::{Ty, Ty::*},
};

pub(super) fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
}
pub(super) fn descriptor(ty: &Ty, idx: &Index) -> Result<String, String> {
    build(ty, idx, &mut vec![], 0)
}
fn build(ty: &Ty, idx: &Index, parents: &mut Vec<Ty>, depth: usize) -> Result<String, String> {
    if depth >= 64 {
        return Err("runtime descriptor nesting limit".into());
    }
    let mut child = |t: &Ty| build(t, idx, parents, depth + 1);
    let mut list = |ts: &[Ty]| {
        ts.iter()
            .map(&mut child)
            .collect::<Result<Vec<_>, _>>()
            .map(|xs| xs.join(","))
    };
    Ok(match ty {
        Unknown | Any => "['Any']".into(),
        Int | Num | Bool | Str | Void | Never | Undef => format!("['{ty}']"),
        Apply(k, ts) => format!("['apply',{},[{}]]", quote(k), list(ts)?),
        Var(k) => format!("['var',{}]", quote(k)),
        Array(t) => format!("['array',{}]", child(t)?),
        Hash(t) => format!("['hash',{}]", child(t)?),
        ScalarRef(t) => format!("['scalar',{}]", child(t)?),
        Tuple(ts) => format!("['tuple',[{}]]", list(ts)?),
        Union(ts) => format!("['union',{}]", list(ts)?),
        Intersection(ts) => format!("['intersection',{}]", list(ts)?),
        Constraint(base, p) => format!(
            "['refined',{},sub {{ local $_ = shift; scalar do {{ {p} }} }},{}]",
            child(base)?,
            quote(p)
        ),
        Record(fields) | Open(fields, _) => {
            let mut pairs = vec![];
            for (k, (v, opt)) in fields {
                pairs.push(format!("{}=>[{},{}]", quote(k), u8::from(*opt), child(v)?))
            }
            let row = if let Open(_, name) = ty {
                format!(",{}", quote(&format!("..{name}")))
            } else {
                String::new()
            };
            format!("['record',+{{{}}}{row}]", pairs.join(","))
        }
        Fn(sig) => format!("['CODE',[{}],{}]", list(&sig.args)?, child(&sig.ret)?),
        Storage(t) => child(t)?,
        TupleRef(ts) => format!("['tuple_ref',[{}]]", list(ts)?),
        Named(name) | Data(name, _) => {
            let prefix = format!("#{name}::");
            // A recursive edge must reuse the exact specialization. An
            // outer Box<Box<Int>> is distinct from its child Box<Int>.
            if let Some(slot) = parents.iter().position(|outer| outer == ty) {
                return Ok(format!("['recursive',{slot}]"));
            }
            // Changing the parameter on every recursive step can produce
            // an infinite family of successively larger specializations.
            if !ty.within_budget() {
                return Err("runtime type expansion limit".into());
            }
            let slot = parents.len();
            parents.push(ty.clone());
            let mut variants = vec![];
            for (key, f) in idx
                .range(prefix.clone()..)
                .take_while(|(k, _)| k.starts_with(&prefix))
            {
                let sig = if let Data(_, args) = ty {
                    let bindings = f
                        .sig
                        .vars
                        .iter()
                        .cloned()
                        .zip(args.iter().map(|x| x.clone().unwrap_or(Any)))
                        .collect();
                    f.sig.subst(&bindings)
                } else {
                    f.sig.clone()
                };
                let payload = sig
                    .args
                    .iter()
                    .map(|t| build(t, idx, parents, depth + 1))
                    .collect::<Result<Vec<_>, _>>()?;
                variants.push(format!(
                    "{}=>[{}]",
                    quote(&key[prefix.len()..]),
                    payload.join(",")
                ))
            }
            parents.pop();
            if variants.is_empty() {
                format!("['named',{}]", quote(name))
            } else {
                format!(
                    "['variant',{},+{{{}}},{slot}]",
                    quote(name),
                    variants.join(",")
                )
            }
        }
        _ => return Err(format!("no executable contract for {}", ty.notation())),
    })
}

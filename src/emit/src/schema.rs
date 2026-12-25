//! Project already resolved contracts to Perl literals. No reparsing of
//! types by the runtime. A predicate is compiled only in an explicit run.
use kataron::{
    types::{Ty, Ty::*},
    workspace::Checked,
};

pub(super) fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
}
pub(super) fn descriptor(ty: &Ty, checked: &Checked<'_>) -> Result<String, String> {
    build(ty, checked, &mut vec![], 0)
}
fn build(
    ty: &Ty,
    checked: &Checked<'_>,
    parents: &mut Vec<Ty>,
    depth: usize,
) -> Result<String, String> {
    if depth >= 64 {
        return Err("runtime descriptor nesting limit".into());
    }
    let mut child = |t: &Ty| build(t, checked, parents, depth + 1);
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
            for (tag, variant) in checked.variants(name) {
                let sig = if let Data(_, args) = ty {
                    let bindings = variant
                        .vars
                        .iter()
                        .cloned()
                        .zip(args.iter().map(|x| x.clone().unwrap_or(Any)))
                        .collect();
                    variant.subst(&bindings)
                } else {
                    variant.clone()
                };
                let payload = sig
                    .args
                    .iter()
                    .map(|t| build(t, checked, parents, depth + 1))
                    .collect::<Result<Vec<_>, _>>()?;
                variants.push(format!("{}=>[{}]", quote(tag), payload.join(",")))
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

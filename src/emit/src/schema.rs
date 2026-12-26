//! Project already resolved contracts to Perl literals. No reparsing of
//! types by the runtime. A predicate is compiled only in an explicit run.
use kataron::{
    types::{Ty, Ty::*},
    workspace::Checked,
};

macro_rules! wire_types {
    ($($variant:ident => $tag:literal ($($field:ident),*))*) => {
        pub(super) enum Wire { $($variant { $($field: String),* }),* }
        impl Wire {
            pub(super) fn render(self) -> String {
                match self {
                    $(Self::$variant { $($field),* } => {
                        let mut output = String::from(concat!("['", $tag, "'"));
                        $(output.push(','); output.push_str(&$field);)*
                        output.push(']');
                        output
                    }),*
                }
            }
        }
    }
}
macro_rules! record_field {
    ($first:ident, $second:ident) => {
        pub(super) struct Field {
            pub(super) $first: String,
            pub(super) $second: String,
        }
        impl Field {
            pub(super) fn render(self) -> String {
                format!("[{},{}]", self.$first, self.$second)
            }
        }
    };
}
macro_rules! runtime_policy {
    (slots [$($slot:ident),+] proof [$($proof:ident),+] brands [$($brand:ident),+]
        wrapper [$($kind:literal),+]) => {
        use kataron::types::Ty;
        pub(crate) fn slot_type(ty: &Ty) -> bool { matches!(ty, $(Ty::$slot)|+) }
        pub(crate) fn proof_type(ty: &Ty) -> bool { matches!(ty, $(Ty::$proof)|+) }
        pub(crate) fn requires_wrapper(kind: &str) -> bool { matches!(kind, $($kind)|+) }
    };
}
mod wire;
use wire::Wire;
pub(crate) use wire::{proof_type, requires_wrapper, slot_type};

/// Imports use installed modules. Standalone programs embed their matching
/// boundary sources and need no external version negotiation.
pub(super) fn runtime_import(native: bool) -> String {
    let module = if native { "Runtime" } else { "Boundary ()" };
    format!(
        "use Kataron::{module}; BEGIN {{ Kataron::Contract::assert_abi('{}') }}\n",
        wire::ABI
    )
}

pub(super) fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
}
pub(super) fn descriptor(ty: &Ty, checked: &Checked<'_>) -> Result<String, String> {
    build(ty, checked, &mut vec![], 0, None)
}
/// Only the outer instance is late-bound. Nested layout types stay lexical.
pub(super) fn receiver_descriptor(
    ty: &Ty,
    checked: &Checked<'_>,
    class: &str,
) -> Result<String, String> {
    ty.class_name().ok_or("invalid __CLASS__ return")?;
    build(ty, checked, &mut vec![], 0, Some(class))
}
fn build(
    ty: &Ty,
    checked: &Checked<'_>,
    parents: &mut Vec<Ty>,
    depth: usize,
    receiver: Option<&str>,
) -> Result<String, String> {
    if depth >= 64 {
        return Err("runtime descriptor nesting limit".into());
    }
    let mut child = |t: &Ty| build(t, checked, parents, depth + 1, None);
    let mut list = |ts: &[Ty]| {
        ts.iter()
            .map(&mut child)
            .collect::<Result<Vec<_>, _>>()
            .map(|xs| xs.join(","))
    };
    Ok(match ty {
        Unknown | Any => Wire::Any {},
        Int => Wire::Int {},
        Num => Wire::Num {},
        Str => Wire::Str {},
        Bool => Wire::Bool {},
        Never => Wire::Never {},
        Undef => Wire::Undef {},
        Void => Wire::Void {},
        Apply(k, ts) => Wire::Apply {
            constructor: quote(k),
            args: format!("[{}]", list(ts)?),
        },
        Var(k) => Wire::Var { name: quote(k) },
        Array(t) => Wire::Array { item: child(t)? },
        Hash(t) => Wire::Hash { item: child(t)? },
        ScalarRef(t) => Wire::Scalar { item: child(t)? },
        Tuple(ts) => Wire::Tuple {
            items: format!("[{}]", list(ts)?),
        },
        Union(ts) => Wire::Union { members: list(ts)? },
        Intersection(ts) => Wire::Intersection { members: list(ts)? },
        Constraint(base, p) => Wire::Refined {
            base: child(base)?,
            predicate: format!("sub {{ local $_ = shift; scalar do {{ {p} }} }}"),
            label: quote(p),
        },
        Record(fields) | Open(fields, _) => {
            let mut pairs = vec![];
            for (k, (v, opt)) in fields {
                let field = wire::Field {
                    optional: u8::from(*opt).to_string(),
                    value: child(v)?,
                };
                pairs.push(format!("{}=>{}", quote(k), field.render()))
            }
            let row = if let Open(_, name) = ty {
                quote(&format!("..{name}"))
            } else {
                "undef".into()
            };
            Wire::Record {
                fields: format!("+{{{}}}", pairs.join(",")),
                row,
            }
        }
        Fn(sig) => Wire::Code {
            args: format!("[{}]", list(&sig.args)?),
            result: child(&sig.ret)?,
        },
        Storage(t) => return child(t),
        TupleRef(ts) => Wire::TupleRef {
            items: format!("[{}]", list(ts)?),
        },
        Named(name) | Object(name) | Generic(name, _) => {
            if let Some(slot) = parents.iter().position(|outer| outer == ty) {
                return Ok(Wire::Recursive {
                    slot: slot.to_string(),
                }
                .render());
            }
            if !ty.within_budget() {
                return Err("runtime type expansion limit".into());
            }
            let args = match ty {
                Generic(_, xs) => xs.as_slice(),
                _ => &[],
            };
            let identity = receiver.map_or_else(|| quote(name), str::to_owned);
            if let Some(fields) = checked.layout(name, args) {
                let slot = parents.len();
                parents.push(ty.clone());
                let layout = build(&fields, checked, parents, depth + 1, None)?;
                parents.pop();
                Wire::Object {
                    name: identity,
                    layout,
                    slot: slot.to_string(),
                }
            } else {
                Wire::Named { name: identity }
            }
        }
        _ => return Err(format!("no executable contract for {}", ty.notation())),
    }
    .render())
}

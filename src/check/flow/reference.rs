//! A guard refines this storage location on one path. It is not an
//! unconditional input requirement on the containing subroutine.
use super::*;

fn reference_kind(t: &Ty) -> Option<&'static str> {
    match t {
        Array(_) | TupleRef(_) => Some("ARRAY"),
        Hash(_) | Record(_) | Open(..) => Some("HASH"),
        ScalarRef(_) => Some("SCALAR"),
        Fn(_) => Some("CODE"),
        Int | Num | Str | Bool | Undef => Some(""),
        _ => None,
    }
}
fn matching_type(t: &Ty, kind: &str, positive: bool) -> Ty {
    match t {
        Union(arms) => arms
            .iter()
            .map(|v| matching_type(v, kind, positive))
            .fold(Never, Ty::join),
        Unknown | Any if positive => match kind {
            "CODE" => Ty::open_code(),
            "ARRAY" => Unknown.array(),
            "HASH" => Hash(Box::new(Unknown)),
            "SCALAR" => ScalarRef(Box::new(Unknown)),
            _ => t.clone(),
        },
        _ if reference_kind(t).is_some_and(|k| (k == kind) != positive) => Never,
        _ => t.clone(),
    }
}

impl Check<'_> {
    pub(super) fn reference_guard(&mut self, cond: Expr<'_>, truth: bool) {
        if truth
            && let Some(class) = self.body.isa_tests.get(&cond.span().start)
            && let Some(var) = cond.field("invocant").filter(|v| v.kind() == "scalar")
            && let Some(slot) = self.env.get_mut(&self.program.binding(var))
            && slot.current == Unknown
            && matches!(
                slot.shape.as_deref(),
                None | Some(relations::Shape::Instance(index::Instance::Invocant))
            )
        {
            slot.shape = Some(std::sync::Arc::new(relations::Shape::Instance(
                index::Instance::Fixed(class.clone()),
            )));
        }
        if !matches!(cond.get("operator"), "eq" | "ne") {
            return;
        }
        let (Some(left), Some(right)) = (cond.field("left"), cond.field("right")) else {
            return;
        };
        let positive = (cond.get("operator") == "eq") == truth;
        for (test, tag) in [(left, right), (right, left)] {
            let Some(kind) = crate::extension::literal(tag) else {
                continue;
            };
            let inst = self.program.instruction(test);
            if !matches!(inst.op, Op::Builtin("ref"))
                || self.imports.contains_key("ref")
                || self.lookup("ref").is_some()
            {
                continue;
            }
            let [arg] = inst.inputs.as_slice() else {
                continue;
            };
            if arg.kind() != "scalar" {
                continue;
            }
            if let Some(slot) = self.env.get_mut(&self.program.binding(*arg)) {
                // ref on a blessed value reports its package, not the
                // representation of its underlying reference.
                if matches!(
                    slot.shape.as_deref(),
                    Some(relations::Shape::Instance(index::Instance::Fixed(_)))
                ) {
                    continue;
                }
                if matches!(kind, "ARRAY" | "HASH" | "CODE" | "SCALAR") {
                    if self.body.inputs.contains_key(&slot.def.start) {
                        self.out
                            .guarded_uses
                            .entry(slot.def.start)
                            .or_default()
                            .insert(format!("ref eq {kind}"));
                    }
                    // An untyped first argument may be a plain callback or
                    // reference. Its position alone does not establish blessing.
                    if positive
                        && matches!(
                            slot.shape.as_deref(),
                            Some(relations::Shape::Instance(index::Instance::Invocant))
                        )
                    {
                        slot.shape = None;
                    }
                    let selected = matching_type(&slot.current, kind, positive);
                    if selected != Never {
                        slot.current = selected;
                    }
                } else if positive
                    && kind.contains("::")
                    && kind.split("::").all(crate::rules::identifier)
                {
                    slot.shape = Some(std::sync::Arc::new(relations::Shape::Instance(
                        index::Instance::Fixed(kind.into()),
                    )));
                }
            }
        }
    }
}

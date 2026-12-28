//! A guard refines this storage location on one path. It is not an
//! unconditional input requirement on the containing subroutine.
use super::*;
use crate::types::Representation;

fn matching_type(t: &Ty, kind: Representation, positive: bool) -> Ty {
    match t {
        Union(arms) => arms
            .iter()
            .map(|v| matching_type(v, kind, positive))
            .fold(Never, Ty::join),
        Unknown | Any if positive => match kind {
            Representation::Code => Ty::open_code(),
            Representation::Array => Unknown.array(),
            Representation::Hash => Hash(Box::new(Unknown)),
            Representation::Scalar => ScalarRef(Box::new(Unknown)),
            Representation::Plain => t.clone(),
        },
        _ if t.representation().is_some_and(|k| (k == kind) != positive) => Never,
        _ => t.clone(),
    }
}

impl Check<'_> {
    pub(super) fn ref_binding(&self, test: Expr<'_>) -> Option<Binding> {
        let inst = self.program.instruction(test);
        if self.standard_fact(test) != Some(crate::stdlib::Fact::ReferenceKind) {
            return None;
        }
        match inst.inputs.as_slice() {
            [arg] if arg.kind() == "scalar" => Some(self.program.binding(*arg)),
            _ => None,
        }
    }

    pub(super) fn reference_guard(&mut self, cond: Expr<'_>, truth: bool) {
        if truth
            && let Some(class) = self.body.tests.class_tests.get(&cond.span().start)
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
        // For known unblessed alternatives, ref returns an empty string
        // exactly on the non-reference arm. Keep opaque and nominal arms
        // on both paths: a package name need not be a true Perl string.
        if let Some(binding) = self.ref_binding(cond) {
            if let Some(slot) = self.env.get_mut(&binding)
                && matches!(slot.current, Union(_))
                && !matches!(
                    slot.shape.as_deref(),
                    Some(relations::Shape::Instance(index::Instance::Fixed(_)))
                )
            {
                let selected = matching_type(&slot.current, Representation::Plain, !truth);
                if selected != Never {
                    slot.current = selected;
                }
            }
            return;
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
            let Some(arg) = self.ref_binding(test) else {
                continue;
            };
            if let Some(slot) = self.env.get_mut(&arg) {
                // ref on a blessed value reports its package, not the
                // representation of its underlying reference.
                if matches!(
                    slot.shape.as_deref(),
                    Some(relations::Shape::Instance(index::Instance::Fixed(_)))
                ) {
                    continue;
                }
                if let Some(shape) = crate::stdlib::policy::reference_tag(kind) {
                    if self.body.params.positions.contains_key(&slot.def.start) {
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
                    let selected = matching_type(&slot.current, shape, positive);
                    if selected != Never {
                        slot.current = selected;
                    }
                } else if positive
                    && kind.contains("::")
                    && kind.split("::").all(crate::source::identifier)
                {
                    slot.shape = Some(std::sync::Arc::new(relations::Shape::Instance(
                        index::Instance::Fixed(kind.into()),
                    )));
                }
            }
        }
    }
}

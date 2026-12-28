//! Read existing facts only. Unknown numeric inputs leave the declared
//! result intact. Failure of an effect guard must retain the effect.
use super::*;
use crate::extension::literal;
use crate::{
    stdlib::{SiteFunction, SiteInput},
    types::reduction::Value,
};

impl Check<'_> {
    pub(super) fn effect_applies(
        &mut self,
        site: Expr<'_>,
        args: &[Expr<'_>],
        op: &SiteFunction,
    ) -> bool {
        !matches!(
            self.site_value(site, args, op, &Unknown, None),
            Some(Value::Bool(false))
        )
    }

    pub(super) fn site_value(
        &mut self,
        site: Expr<'_>,
        args: &[Expr<'_>],
        op: &SiteFunction,
        result: &Ty,
        frame: Option<&Frame>,
    ) -> Option<Value> {
        use SiteInput::*;
        op.try_run(|input| {
            Some(match input {
                Arity => Value::Int(isize::try_from(args.len()).ok()),
                Inside => Value::Bool(site.inside_subroutine()),
                LocalFrame => Value::Bool(
                    self.body.params.open || self.env.contains_key(&Binding::Named("@_".into())),
                ),
                Arguments(i) => {
                    Value::Bool(args.get(i).copied().is_some_and(crate::ir::is_arguments))
                }
                Fresh(i) => Value::Bool(args.get(i).is_some_and(|&v| {
                    matches!(
                        crate::ir::ungroup(v).without_hashref_plus().kind(),
                        "anonymous_hash_expression" | "anonymous_array_expression"
                    )
                })),
                ContainerKey => Value::Type(frame?.key.clone()),
                ContainerValue => Value::Type(frame?.value.clone()),
                FirstOrTopic => Value::Type(
                    frame?
                        .first
                        .clone()
                        .unwrap_or_else(|| self.incoming(&Binding::Named("$_".into()))),
                ),
                Result => Value::Type(result.clone()),
                List => match result {
                    Context(_, list) => Value::Seq(*list.clone()),
                    _ => return None,
                },
                Integer(i) | Minimum(i) => {
                    let n = args.get(i).and_then(|&v| match input {
                        Integer(_) => aggregate::decimal_offset(v.text()),
                        _ => isize::try_from(self.minimum_bytes(v)).ok(),
                    });
                    Value::Int(Some(n?))
                }
            })
        })?
        .map_err(|reason| self.out.emit(site.span(), "Unchecked", reason))
        .ok()
    }
}

impl Check<'_> {
    pub(super) fn minimum_bytes(&self, input: Expr<'_>) -> usize {
        if let Some(&n) = self.body.tests.byte_bounds.get(&input.id()) {
            return n;
        }
        if input.kind() == "scalar"
            && let Some(slot) = self.env.get(&self.program.binding(input))
        {
            if let Some(relations::Shape::Text(s)) = slot.shape.as_deref()
                && s.is_ascii()
            {
                return s.len();
            }
            return slot.minimum_length();
        }
        literal(input).filter(|s| s.is_ascii()).map_or(0, str::len)
    }
}

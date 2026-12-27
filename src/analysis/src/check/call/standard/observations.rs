//! Read existing facts only. Unknown numeric inputs leave the declared
//! result intact. Failure of an effect guard must retain the effect.
use super::*;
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
        first: Option<&Ty>,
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
                FirstOrTopic => Value::Type(
                    first
                        .cloned()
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

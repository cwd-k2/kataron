//! A small read-only set of assumptions for unmodified Perl projects.
//! Resolve qualified names only. Never load code or use these as a proof.
use super::*;
use std::sync::LazyLock;

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Behavior {
    Throw,
    Warn,
    NumericGuard,
    ClassName,
    TimeOfDay,
    Address,
}
static EXTERNAL: LazyLock<BTreeMap<String, Behavior>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../definitions/perl.json"))
        .expect("bundled Perl definitions")
});
impl Check<'_> {
    pub(super) fn external(&self, name: &str) -> Option<Behavior> {
        let key = self.imports.get(name).map_or(name, String::as_str);
        if !key.contains("::")
            || self
                .idx
                .get(key)
                .or_else(|| self.idx.get(&qualify(&self.pkg, name)))
                .is_some_and(|f| {
                    f.annotated || !matches!(EXTERNAL.get(key), Some(Behavior::NumericGuard))
                })
        {
            return None;
        }
        EXTERNAL.get(key).copied()
    }
    pub(super) fn assumed_call(
        &mut self,
        site: Expr<'_>,
        name: &str,
        args: &[Expr<'_>],
    ) -> Option<Ty> {
        let behavior = self.external(name)?;
        if self.idx.contains_key(&qualify(&self.pkg, name)) {
            return None;
        }
        if matches!(behavior, Behavior::TimeOfDay) && args.is_empty() {
            self.observe(site, name, &Effects::label("IO"));
            return Some(builtins::contexts(Num, Tuple(vec![Int, Int])));
        }
        if !matches!(behavior, Behavior::Throw | Behavior::Warn)
            && (args.len() != 1 || lists::spread_node(args[0]))
        {
            return None;
        }
        // A unary prototype binds more tightly than == or !=. Without
        // prototype information Perl's source grammar groups the comparison
        // as the function argument. Visit the real operands exactly once.
        if matches!(behavior, Behavior::Address)
            && site.kind() == "ambiguous_function_call_expression"
            && matches!(args[0].get("operator"), "==" | "!=")
            && args[0].field("right").is_some_and(|r| {
                matches!(self.external(r.get("function")), Some(Behavior::Address))
            })
        {
            let left = args[0].field("left")?;
            let right = args[0].field("right")?;
            let a = self.scalar(left);
            let b = self.scalar(right);
            if matches!(a, Undef | Int | Num | Str | Bool) || b == Undef {
                self.out.emit(
                    site.span(),
                    "TypeMismatch",
                    "reference identity needs references",
                );
            }
            return Some(Bool);
        }
        let mut arg = Unknown;
        for a in args {
            arg = self.list_value(*a);
        }
        Some(match behavior {
            Behavior::TimeOfDay => return None,
            Behavior::Throw => {
                self.observe(site, name, &Effects::label("Exn"));
                Never
            }
            Behavior::Warn => {
                self.observe(site, name, &Effects::label("IO"));
                Unknown
            }
            Behavior::NumericGuard => Bool,
            Behavior::Address => match arg {
                Array(_) | Hash(_) | TupleRef(_) | Record(_) | Open(..) | ScalarRef(_) | Fn(_) => {
                    Int
                }
                Str | Bool | Int | Num | Undef => Undef,
                _ => Int.nullable(),
            },
            Behavior::ClassName => Str.nullable(),
        })
    }
}

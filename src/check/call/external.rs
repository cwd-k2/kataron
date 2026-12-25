//! A small read-only set of assumptions for unmodified Perl projects.
//! Resolve qualified names only. Never load code or use these as a proof.
use super::*;
use std::sync::LazyLock;

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::check) enum Behavior {
    Throw,
    Warn,
    Stringify,
    NumericGuard,
    ClassName,
    TimeOfDay,
    Address,
    Weaken,
    Predicate,
}
pub(in crate::check) fn defaults(module: &str) -> Vec<&'static str> {
    EXTERNAL
        .defaults
        .get(module)
        .map(|names| names.iter().map(String::as_str).collect())
        .unwrap_or_default()
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Definitions {
    defaults: BTreeMap<String, Vec<String>>,
    builtins: BTreeMap<String, Behavior>,
    functions: BTreeMap<String, library::Model>,
    methods: BTreeMap<String, library::Model>,
}
static EXTERNAL: LazyLock<Definitions> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../definitions/perl.json"))
        .expect("bundled Perl definitions")
});
pub(super) fn model(name: &str, method: bool) -> Option<library::Model> {
    let entries = if method {
        &EXTERNAL.methods
    } else {
        &EXTERNAL.functions
    };
    entries.get(name).copied()
}
impl Check<'_> {
    pub(in crate::check) fn external(&self, name: &str) -> Option<Behavior> {
        let key = self.imports.get(name).map_or(name, String::as_str);
        if !key.contains("::")
            || self
                .idx
                .get(key)
                .or_else(|| self.idx.get(&qualify(&self.pkg, name)))
                .is_some_and(|f| {
                    f.annotated
                        || !matches!(EXTERNAL.builtins.get(key), Some(Behavior::NumericGuard))
                })
        {
            return None;
        }
        EXTERNAL.builtins.get(key).copied()
    }
    pub(in crate::check) fn assumed_call(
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
        // A unary prototype before a short-circuit operator guards
        // just its first operand. Let normal flow check the rest, once.
        if matches!(behavior, Behavior::NumericGuard)
            && site.kind() == "ambiguous_function_call_expression"
        {
            let root = args[0];
            let test = root.field("condition").unwrap_or(root);
            if matches!(test.get("operator"), "&&" | "||")
                && let Some(v) = test.field("left").filter(|v| v.kind() == "scalar")
            {
                self.body.numeric_tests.insert(v.span().start);
                return Some(self.expr(root));
            }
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
            Behavior::NumericGuard | Behavior::Predicate => Bool,
            Behavior::Weaken => {
                let key = self.program.binding(args[0]);
                let weak = arg.clone().nullable();
                if let Some(bound) = self.binding_bound(&key).cloned() {
                    self.check_arg(args[0], &bound, &weak, "weak reference");
                }
                self.forget(&key);
                if let Some(slot) = self.env.get_mut(&key) {
                    slot.current = weak;
                    self.body.writes.extend(&slot.origins);
                }
                self.body.uncertain = true;
                Undef
            }
            Behavior::Address => match arg {
                Array(_) | Hash(_) | TupleRef(_) | Record(_) | Open(..) | ScalarRef(_) | Fn(_) => {
                    Int
                }
                Str | Bool | Int | Num | Undef => Undef,
                _ => Int.nullable(),
            },
            Behavior::ClassName => Str.nullable(),
            Behavior::Stringify => Str,
        })
    }
}

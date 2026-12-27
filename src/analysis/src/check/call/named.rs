use super::*;
use crate::extension::literal;
use crate::stdlib::dispatch::DISPATCH;

impl Check<'_> {
    pub(in crate::check) fn named_arguments(
        &mut self,
        origin: Expr<'_>,
        target: &str,
        args: &[Expr<'_>],
    ) -> Option<Ty> {
        if self.idx.contains_key(target) {
            return None;
        }
        let (owner, name) = target.rsplit_once("::")?;
        self.idx.read_class(owner);
        if name == DISPATCH.constructor && self.hierarchy.is_role(owner) {
            return None;
        }
        let mut signatures = self.hierarchy.members(owner).filter_map(|class| {
            self.idx
                .get(&crate::index::MemberKey::Named(&format!("{class}::{name}")).key())
        });
        let binding = signatures.next()?;
        let mut bindings = Bindings::new();
        let Record(mut fields) = binding.sig.args.first()?.clone() else {
            return None;
        };
        if binding.generated == Some(index::Accessor::Constructor) {
            for parent in signatures {
                if let Some(Record(base)) = parent.sig.args.first() {
                    for (key, field) in base {
                        fields.entry(key.clone()).or_insert_with(|| field.clone());
                    }
                }
            }
        }
        self.unknown_effect();
        let mut seen = BTreeSet::new();
        let mut dynamic = !args.len().is_multiple_of(2);
        for pair in args.chunks(2) {
            let Some((key, value)) = literal(pair[0]).zip(pair.get(1)) else {
                dynamic = true;
                for &node in pair {
                    self.expr(node);
                }
                continue;
            };
            let got = self.expr(*value);
            if let Some((want, _)) = fields.get(key) {
                want.bind(&got, &mut bindings);
                self.check_arg(
                    *value,
                    &want.subst(&bindings),
                    &got,
                    &format!("{target} argument {key}"),
                );
            } else {
                self.out.emit(
                    pair[0].span(),
                    "Unchecked",
                    format!("unknown named argument {key}"),
                )
            }
            seen.insert(key);
        }
        if dynamic {
            self.out
                .emit(origin.span(), "Unchecked", "dynamic named arguments");
        } else {
            for (key, (_, optional)) in &fields {
                if !optional && !seen.contains(key.as_str()) {
                    self.out.emit(
                        origin.span(),
                        "MissingField",
                        format!("{target} requires {key}"),
                    );
                }
            }
        }
        let mut result = binding.sig.ret.subst(&bindings);
        if name == DISPATCH.constructor && binding.generated == Some(index::Accessor::Constructor) {
            match &mut result {
                Object(c) | Generic(c, _) => *c = owner.into(),
                _ => {}
            }
        }
        Some(result)
    }
}

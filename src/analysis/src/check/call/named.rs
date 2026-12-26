use super::*;
use crate::extension::literal;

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
        let binding = self.idx.get(&format!("#named:{target}"))?;
        let Record(fields) = &binding.sig.args[0] else {
            return None;
        };
        self.body.effects.mark_unknown();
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
                self.check_arg(*value, want, &got, &format!("{target} argument {key}"));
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
            for (key, (_, optional)) in fields {
                if !optional && !seen.contains(key.as_str()) {
                    self.out.emit(
                        origin.span(),
                        "MissingField",
                        format!("{target} requires {key}"),
                    );
                }
            }
        }
        Some(binding.sig.ret.clone())
    }
}

use super::*;
use crate::extension::literal;

impl Check<'_> {
    pub(super) fn constructor(
        &mut self,
        receiver: Expr<'_>,
        method: &str,
        args: &[Expr<'_>],
    ) -> Option<Ty> {
        let pkg = receiver.text();
        if receiver.kind() != "bareword" || self.idx.contains_key(&format!("{pkg}::{method}")) {
            return None;
        }
        let ctor = self.idx.get(&format!("#factory:{pkg}::{method}"))?;
        let Record(fields) = &ctor.sig.args[0] else {
            return None;
        };
        self.body.uncertain = true;
        let mut seen = BTreeSet::new();
        let mut dynamic = args.len() % 2 != 0;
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
                self.check_arg(*value, want, &got, &format!("{pkg} attribute {key}"));
            } else {
                self.out.emit(
                    pair[0].span(),
                    "Unchecked",
                    format!("unknown constructor key {key}"),
                )
            }
            seen.insert(key);
        }
        if dynamic {
            self.out.emit(
                receiver.span(),
                "Unchecked",
                "dynamic constructor arguments",
            );
        } else {
            for (key, (_, optional)) in fields {
                if !optional && !seen.contains(key.as_str()) {
                    self.out.emit(
                        receiver.span(),
                        "MissingField",
                        format!("{pkg} requires {key}"),
                    );
                }
            }
        }
        Some(ctor.sig.ret.clone())
    }
}

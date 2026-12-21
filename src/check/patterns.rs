use super::*;
use crate::types::Sig;
impl Check<'_> {
    pub(super) fn closure(&mut self, n: Expr<'_>, params: &[Ty]) -> Ty {
        let Some(block) = n.field("body") else {
            return Unknown;
        };
        let outer = std::mem::take(&mut self.body);
        let env = self.env.clone();
        let mut args = vec![];
        for (i, p) in index::params(n).iter().enumerate() {
            let t = params.get(i).cloned().unwrap_or(Unknown);
            if let Some(v) = p.child("scalar") {
                self.define(v, Some(t.clone()), t.clone())
            }
            args.push(t)
        }
        let tail = self.block(block, true);
        self.check_effects(n, "callback", None);
        let body = std::mem::replace(&mut self.body, outer);
        self.env = env;
        let ret = body.returns.into_iter().fold(tail, Ty::join);
        Fn(Box::new(Sig {
            requires: vec![],
            args,
            vars: vec![],
            ret,
            effects: (!body.uncertain).then_some(body.effects),
        }))
    }
    pub(super) fn match_arms(&mut self, n: Expr<'_>, args: &[Expr<'_>]) -> Ty {
        if args.len() < 3 || args.len() % 2 == 0 {
            self.out.emit(
                n.span(),
                "InvalidMatch",
                "expected a value and tag/handler pairs",
            );
            return Unknown;
        }
        let value = self.expr(args[0]);
        let (family, arguments) = match &value {
            Data(name, args) => (name.as_str(), args.as_slice()),
            Named(name) => (name.as_str(), &[][..]),
            _ => ("", &[][..]),
        };
        let prefix = format!("#{family}::");
        let mut missing = self
            .idx
            .keys()
            .filter_map(|k| k.strip_prefix(&prefix))
            .collect::<BTreeSet<_>>();
        if missing.is_empty() {
            self.out.emit(
                args[0].span(),
                "InvalidMatch",
                format!("expected a tagged value, got {value}"),
            );
            return Unknown;
        }
        let mut result = Never;
        for pair in args[1..].chunks_exact(2) {
            let tag = pair[0].text().trim_matches(['\'', '"']);
            if !missing.remove(tag) {
                self.out.emit(
                    pair[0].span(),
                    "InvalidArm",
                    format!("unknown or repeated tag {tag}"),
                );
                continue;
            }
            let constructor = &self.idx[&format!("{prefix}{tag}")];
            if pair[1].kind() != "anonymous_subroutine_expression" {
                self.out
                    .emit(pair[1].span(), "InvalidArm", "expected a subroutine");
                continue;
            }
            let bindings = constructor
                .sig
                .vars
                .iter()
                .cloned()
                .zip(arguments.iter().map(|a| a.clone().unwrap_or(Never)))
                .collect();
            let payload = constructor.sig.subst(&bindings).args;
            if let Fn(sig) = self.closure(pair[1], &payload) {
                if sig.args.len() != constructor.minimum {
                    self.out.emit(
                        pair[1].span(),
                        "ArityMismatch",
                        format!("wrong payload count for {tag}"),
                    )
                }
                if let Some(effects) = sig.effects {
                    self.observe(pair[1], tag, &effects)
                } else {
                    self.body.uncertain = true
                }
                result = result.join(sig.ret)
            }
        }
        if !missing.is_empty() {
            self.out.emit(
                n.span(),
                "NonExhaustive",
                format!(
                    "missing {}",
                    missing.into_iter().collect::<Vec<_>>().join(", ")
                ),
            )
        }
        result
    }
}

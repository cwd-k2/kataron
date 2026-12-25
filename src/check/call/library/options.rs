//! A literal option specification describes a possible write, not a
//! guarantee that the user supplied that option.
use super::*;

fn option_value(spec: &str) -> Option<Ty> {
    let (names, kind) = spec.split_once(['=', ':']).unwrap_or((spec, ""));
    if names.is_empty()
        || !names
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-|!?+".contains(c))
    {
        return None;
    }
    match kind {
        "" | "i" | "o" => Some(Int),
        "s" => Some(Str),
        "f" => Some(Num),
        _ => None,
    }
}
impl Check<'_> {
    pub(super) fn options(&mut self, site: Expr<'_>, args: &[(Expr<'_>, Ty)]) -> Ty {
        self.observe(site, "option parsing", &Effects::label("IO"));
        let mut pairs = args.chunks_exact(2);
        let mut writes = vec![];
        for pair in pairs.by_ref() {
            let spec = crate::extension::literal(pair[0].0).and_then(option_value);
            let target = pair[1].0;
            let var = target
                .first()
                .filter(|_| target.kind() == "refgen_expression")
                .map(|v| v.field("variable").unwrap_or(v));
            match (spec, var) {
                (Some(ty), Some(v)) if v.kind() == "scalar" => writes.push((v, ty)),
                _ => {
                    return self.unresolved(
                        site,
                        args,
                        "dynamic option specification or destination".into(),
                    );
                }
            }
        }
        if !pairs.remainder().is_empty() {
            return self.unresolved(site, args, "unpaired option specification".into());
        }
        for (var, value) in writes {
            let key = self.program.binding(var);
            if let Some(bound) = self.binding_bound(&key).cloned() {
                self.check_arg(var, &bound, &value, "option destination");
            }
            self.forget(&key);
            if let Some(slot) = self.env.get_mut(&key) {
                slot.current = slot.current.clone().join(value);
                self.body.writes.extend(&slot.origins);
            }
            self.body.facts.invalidate(var.text());
        }
        Bool
    }
}

//! Human-facing notation is independent of the proof and XS wire formats.
use super::*;
impl Effects {
    pub fn notation(&self) -> String {
        if self.is_empty() {
            return "Pure".into();
        }
        self.labels
            .iter()
            .chain(&self.vars)
            .cloned()
            .collect::<Vec<_>>()
            .join(" | ")
    }
}
fn list(types: &[Ty]) -> String {
    types
        .iter()
        .map(Ty::notation)
        .collect::<Vec<_>>()
        .join(", ")
}
impl Ty {
    pub fn notation(&self) -> String {
        match self {
            Unknown => "Unchecked".into(),
            Tuple(ts) => format!("Tuple<{}>", list(ts)),
            TupleRef(ts) => format!("TupleRef<{}>", list(ts)),
            Array(t) => format!("ArrayRef<{}>", t.notation()),
            Hash(t) => format!("HashRef<{}>", t.notation()),
            ScalarRef(t) => format!("ScalarRef<{}>", t.notation()),
            Constraint(t, p) => format!("{} {{ {p} }}", t.notation()),
            Open(fs, _) | Record(fs) => {
                let mut fields = fs
                    .iter()
                    .map(|(k, (t, o))| {
                        format!("{k}{}: {}", if *o { "?" } else { "" }, t.notation())
                    })
                    .collect::<Vec<_>>();
                if let Open(_, r) = self {
                    fields.push(format!("..{r}"))
                }
                format!("+{{ {} }}", fields.join(", "))
            }
            Data(n, xs) => format!(
                "{n}<{}>",
                xs.iter()
                    .map(|x| x.as_ref().map_or_else(|| "_".into(), Ty::notation))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Union(ts) => ts.iter().map(Ty::notation).collect::<Vec<_>>().join(" | "),
            EffectSet(es) => es.notation(),
            Fn(sig) => sig.notation(),
            _ => self.to_string(),
        }
    }
}
impl Sig {
    pub fn notation(&self) -> String {
        let mut s = String::new();
        if !self.vars.is_empty() {
            let vars = self
                .vars
                .iter()
                .map(|v| {
                    if let Some(e) = v.strip_prefix('!') {
                        format!("{e}: Effect")
                    } else if let Some(r) = v.strip_prefix("..") {
                        format!("{r}: Row")
                    } else {
                        format!("{v}: Type")
                    }
                })
                .collect::<Vec<_>>();
            s.push_str(&format!("<{}>", vars.join(", ")))
        }
        if let Some(e) = &self.effects {
            s.push_str(&format!("[{}]", e.notation()))
        }
        s.push_str(&format!(
            "({}) -> {}",
            list(&self.args),
            self.ret.notation()
        ));
        if !self.requires.is_empty() {
            s.push_str(" where ");
            s.push_str(
                &self
                    .requires
                    .iter()
                    .map(|g| match g {
                        Judgment::Predicate(n, ts) => format!("{n}<{}>", list(ts)),
                        Judgment::Subtype(a, b) => {
                            format!("IsSubtype<{}, {}>", a.notation(), b.notation())
                        }
                        Judgment::Effects(Some(a), Some(b)) => {
                            format!("IsSubset<{}, {}>", a.notation(), b.notation())
                        }
                        _ => g.to_string(),
                    })
                    .collect::<Vec<_>>()
                    .join(" & "),
            )
        }
        s
    }
}

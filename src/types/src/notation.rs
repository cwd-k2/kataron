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
            .chain(self.products.iter().map(|term| term.notation()))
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
            Context(s, l) => {
                let list = match l.as_ref() {
                    Array(elem) => format!("Array<{}>", elem.notation()),
                    other => other.notation(),
                };
                format!("scalar {} / list {list}", s.notation())
            }
            Storage(t) => match &**t {
                Array(e) => format!("Array<{}>", e.notation()),
                Hash(e) => format!("Hash<{}>", e.notation()),
                _ => t.notation(),
            },
            Intersection(ts) => ts.iter().map(Ty::notation).collect::<Vec<_>>().join(" & "),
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
            Generic(n, xs) => format!(
                "{n}<{}>",
                xs.iter().map(Ty::notation).collect::<Vec<_>>().join(", ")
            ),
            Union(ts) => ts.iter().map(Ty::notation).collect::<Vec<_>>().join(" | "),
            EffectSet(es) => es.notation(),
            Fn(sig) => sig.notation(),
            Apply(n, t) => format!("{}<{}>", n.trim_start_matches('^'), list(t)),
            Constructor(_) => "Type -> Type".into(),
            Static(s) => match &**s {
                super::Static::Rule(_) => "Rule".into(),
                super::Static::Goal(_) => "Goal".into(),
                super::Static::Function(f) => f.notation(),
                super::Static::Constant(v) => match v {
                    crate::reduction::Value::Int(Some(n)) => n.to_string(),
                    crate::reduction::Value::Bool(b) => b.to_string(),
                    crate::reduction::Value::Str(s) => format!("{s:?}"),
                    v => v.kind().label().to_string(),
                },
                super::Static::Predicate(..) => "predicate".into(),
                super::Static::Proposition(_) => "Prop".into(),
                super::Static::Kind(..) => "Kind".into(),
                super::Static::EffectFunction(_) => "Effect -> Effect".into(),
                super::Static::Evidence(_) => "proof".into(),
                super::Static::ProofFunction(t) | super::Static::Value(t) => t.notation(),
            },
            Named(n) | Var(n) => n.clone(),
            Object(name) => format!("Object<{name}>"),
            Interpolated | Any | Never | Void | Undef | Int | Num | Str | Bool => {
                format!("{self:?}")
            }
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
                    if v.starts_with('^') {
                        let name = v.trim_start_matches('^');
                        let n = v.len() - name.len();
                        let input = if n == 1 {
                            "Type".to_owned()
                        } else {
                            format!("({})", vec!["Type"; n].join(", "))
                        };
                        format!("{name}: {input} -> Type")
                    } else if let Some(e) = v.strip_prefix('!') {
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
            if self.implicit_args {
                "...".into()
            } else {
                list(&self.args)
            },
            self.ret.notation()
        ));
        if !self.requires.is_empty() {
            s.push_str(" where ");
            s.push_str(
                &self
                    .requires
                    .iter()
                    .map(Judgment::notation)
                    .collect::<Vec<_>>()
                    .join(" & "),
            )
        }
        s
    }
}

impl Judgment {
    pub fn notation(&self) -> String {
        fn all(gs: &[Judgment]) -> String {
            gs.iter()
                .map(Judgment::notation)
                .collect::<Vec<_>>()
                .join(" & ")
        }
        match self {
            Self::Predicate(n, ts) => format!("{n}<{}>", list(ts)),
            Self::Subtype(a, b) => format!("IsSubtype<{}, {}>", a.notation(), b.notation()),
            Self::Effects(Some(a), Some(b)) => {
                format!("IsSubset<{}, {}>", a.notation(), b.notation())
            }
            Self::Or(arms) => format!(
                "({})",
                arms.iter().map(|g| all(g)).collect::<Vec<_>>().join(" | ")
            ),
            Self::Implies(a, b) => format!("Implies<{}, {}>", all(a), all(b)),
            Self::Decision(n, p, v) => format!("{n}({v}) [{p}]"),
            Self::Condition(c) => c.clone(),
            Self::Effects(..) => "unknown effect bound".into(),
        }
    }
}

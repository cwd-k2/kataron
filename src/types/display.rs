use super::*;
fn rendered<T: fmt::Display>(xs: &[T], sep: &str) -> String {
    xs.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(sep)
}
impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Data(n, args) => {
                let args = args
                    .iter()
                    .map(|x| x.as_ref().map_or_else(|| "_".into(), ToString::to_string))
                    .collect::<Vec<_>>();
                write!(f, "{}({})", n, args.join(", "))
            }
            Named(n) | Var(n) | Refined(n, _) => write!(f, "{n}"),
            Array(t) => write!(f, "[{t}]"),
            Hash(t) => write!(f, "{{{t}}}"),
            EffectSet(row) => write!(f, "{row}"),
            Open(fs, _) | Record(fs) => write!(
                f,
                "{{{}}}",
                fs.iter()
                    .map(|(k, (t, o))| format!("{}{}: {}", k, if *o { "?" } else { "" }, t))
                    .chain(match self {
                        Open(_, r) => Some(format!("..{r}")),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Union(ts) if ts.last() == Some(&Undef) && ts.len() >= 2 => {
                let present = &ts[..ts.len() - 1];
                if present.len() == 1 {
                    write!(f, "{}?", present[0])
                } else {
                    write!(f, "({})?", rendered(present, " | "))
                }
            }
            Union(ts) => write!(f, "{}", rendered(ts, " | ")),
            Fn(s) => write!(f, "({s})"),
            t => write!(f, "{t:?}"),
        }
    }
}
impl fmt::Display for Sig {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if !self.args.is_empty() {
            write!(f, "{} ", rendered(&self.args, ", "))?
        }
        write!(f, "-> {}", self.ret)?;
        if let Some(e) = &self.effects {
            write!(f, " {e}")?
        }
        if !self.requires.is_empty() {
            write!(f, " where {}", rendered(&self.requires, ", "))?;
        }
        Ok(())
    }
}
impl fmt::Display for Judgment {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Effects(Some(a), Some(b)) => write!(f, "{a} <: {b}"),
            Self::Effects(..) => write!(f, "unknown effect bound"),
            Self::Subtype(a, b) => write!(f, "{a} <: {b}"),
            Self::Predicate(name, ts) => write!(f, "{name}({})", rendered(ts, ", ")),
        }
    }
}

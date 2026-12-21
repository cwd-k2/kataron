//! Conversion between the core type algebra and terms used in judgments.
use super::{Result, Rules, Term, Term::*};
use crate::{
    extension::literal,
    signature,
    syntax::Expr,
    types::{Names, Sig, Ty, Ty::*},
};
pub(super) fn encode(t: &Ty) -> Term {
    match t {
        Array(x) => List(vec!["array".into(), encode(x)]),
        Hash(x) => List(vec!["hash".into(), encode(x)]),
        Data(n, args) => List(
            std::iter::once("data".into())
                .chain(std::iter::once(n.as_str().into()))
                .chain(
                    args.iter()
                        .map(|arg| arg.as_ref().map_or_else(|| "_".into(), encode)),
                )
                .collect(),
        ),
        Named(n) => List(vec!["named".into(), n.as_str().into()]),
        Refined(n, x) => List(vec!["refined".into(), n.as_str().into(), encode(x)]),
        Union(ts) => List(
            std::iter::once("union".into())
                .chain(ts.iter().map(encode))
                .collect(),
        ),
        Record(fs) => List(
            std::iter::once("record".into())
                .chain(fs.iter().map(|(k, (t, opt))| {
                    List(vec![
                        k.as_str().into(),
                        encode(t),
                        if *opt { "optional" } else { "required" }.into(),
                    ])
                }))
                .collect(),
        ),
        Fn(_) | Var(_) => List(vec!["opaque".into(), Atom(t.to_string())]),
        _ => Atom(t.to_string()),
    }
}
pub(super) fn decode(t: &Term, names: &Names) -> Result<Ty> {
    match t {
        Atom(s) => signature::value(s, names),
        List(ts) => match ts.as_slice() {
            [Atom(k), v] if k == "maybe" => Ok(decode(v, names)?.nullable()),
            [Atom(k), v] if k == "array" => Ok(decode(v, names)?.array()),
            [Atom(k), v] if k == "hash" => Ok(Hash(Box::new(decode(v, names)?))),
            [Atom(k), Atom(n)] if k == "named" && n.split("::").all(super::identifier) => {
                Ok(Named(n.clone()))
            }
            [Atom(k), rest @ ..] if k == "union" && !rest.is_empty() => rest
                .iter()
                .try_fold(Never, |acc, t| Ok(acc.join(decode(t, names)?))),
            _ => Err("unsupported type term".into()),
        },
    }
}
pub(crate) struct Model {
    pub signature: Option<Sig>,
    pub result: Option<Ty>,
    pub modeled: bool,
}
impl Rules {
    pub(crate) fn typed_calls(&self) -> bool {
        self.needs.contains("type")
    }
    pub(crate) fn call(
        &self,
        key: &str,
        args: &[Expr<'_>],
        typed: Option<&[(Expr<'_>, Ty)]>,
        names: &Names,
    ) -> Result<Model> {
        let mut model = Model {
            signature: None,
            result: None,
            modeled: false,
        };
        if !["call", "literal", "type", "arity"]
            .iter()
            .any(|k| self.needs.contains(*k))
        {
            return Ok(model);
        }
        let mut input = vec![vec!["call".into(), key.into()]];
        if !args
            .iter()
            .any(|a| matches!(a.kind(), "array" | "hash" | "list_expression"))
        {
            input.push(vec!["arity".into(), Atom(args.len().to_string())]);
            for (i, &arg) in args.iter().enumerate() {
                if let Some(s) = literal(arg) {
                    input.push(vec!["literal".into(), Atom(i.to_string()), s.into()])
                }
            }
            if let Some(typed) = typed {
                for (i, (_, t)) in typed.iter().enumerate() {
                    if !matches!(t, Unknown | Void | Never) {
                        input.push(vec!["type".into(), Atom(i.to_string()), encode(t)])
                    }
                }
            }
        }
        let db = self.evaluate(input)?;
        if let Some([msg]) = db.rows("reject").next() {
            return Err(msg.text()?.into());
        }
        let mut sigs = db.rows("signature").peekable();
        let rows = if sigs.peek().is_some() {
            sigs.collect::<Vec<_>>()
        } else {
            db.rows("fallback").collect()
        };
        for row in rows {
            let [m, s] = row else {
                return Err("bad signature conclusion".into());
            };
            let empty = Names::new();
            let sig = signature::signature(s.text()?, self.types.get(m.text()?).unwrap_or(&empty))?;
            if model.signature.replace(sig).is_some() {
                return Err("ambiguous signature".into());
            }
        }
        for row in db.rows("result") {
            let [t] = row else {
                return Err("bad result conclusion".into());
            };
            if model.result.replace(decode(t, names)?).is_some() {
                return Err("ambiguous result".into());
            }
        }
        model.modeled = db.rows("recognize").next().is_some()
            || model.result.is_some()
            || model.signature.is_some();
        Ok(model)
    }
}

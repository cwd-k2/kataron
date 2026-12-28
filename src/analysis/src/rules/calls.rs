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
        Tuple(xs) | TupleRef(xs) => List(
            std::iter::once(if matches!(t, Tuple(_)) {
                "tuple".into()
            } else {
                "tupleRef".into()
            })
            .chain(xs.iter().map(encode))
            .collect(),
        ),
        Array(x) => List(vec!["array".into(), encode(x)]),
        Hash(x) => List(vec!["hash".into(), encode(x)]),
        Generic(n, args) => List(
            std::iter::once("instance".into())
                .chain(std::iter::once(n.as_str().into()))
                .chain(args.iter().map(encode))
                .collect(),
        ),
        Object(n) => List(vec!["instance".into(), n.as_str().into()]),
        Named(n) => List(vec!["named".into(), n.as_str().into()]),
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
        EffectSet(e) if e.has_products() => List(vec!["opaque".into(), Atom(t.to_string())]),
        EffectSet(e) => List(vec![
            "effects".into(),
            List(
                e.labels
                    .iter()
                    .cloned()
                    .map(Atom)
                    .chain(e.vars.iter().map(|v| Atom(format!("..{v}"))))
                    .collect(),
            ),
        ]),
        Open(..) | Fn(_) | Var(_) => List(vec!["opaque".into(), Atom(t.to_string())]),
        _ => Atom(t.to_string()),
    }
}
pub(super) fn decode(t: &Term, names: &Names) -> Result<Ty> {
    match t {
        Atom(s) => signature::contract::value(s, names, &[]),
        List(ts) => match ts.as_slice() {
            [Atom(k), fields @ ..] if k == "record" => {
                let mut result = std::collections::BTreeMap::new();
                for field in fields {
                    let List(row) = field else {
                        return Err("invalid field".into());
                    };
                    let [Atom(name), value, Atom(presence)] = row.as_slice() else {
                        return Err("invalid record field".into());
                    };
                    let optional = match presence.as_str() {
                        "required" => false,
                        "optional" => true,
                        _ => return Err("invalid field presence".into()),
                    };
                    if result
                        .insert(name.clone(), (decode(value, names)?, optional))
                        .is_some()
                    {
                        return Err("duplicate field".into());
                    }
                }
                Ok(Record(result))
            }
            [Atom(k), items @ ..] if k == "tuple" || k == "tupleRef" => {
                let items = items
                    .iter()
                    .map(|item| decode(item, names))
                    .collect::<Result<Vec<_>>>()?;
                Ok(if k == "tuple" {
                    Tuple(items)
                } else {
                    TupleRef(items)
                })
            }
            [Atom(k), v] if k == "maybe" => Ok(decode(v, names)?.nullable()),
            [Atom(k), v] if k == "array" => Ok(decode(v, names)?.array()),
            [Atom(k), v] if k == "hash" => Ok(Hash(Box::new(decode(v, names)?))),
            [Atom(k), Atom(n)] if k == "instance" && n.split("::").all(super::identifier) => {
                Ok(Object(n.clone()))
            }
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
// Only a clause consuming typed observations can require a second
// resolution pass. A literal call premise restricts that pass to one key.
// Unguarded and variable call premises must remain applicable everywhere.
#[derive(Default, Clone)]
pub(super) struct TypedTargets {
    all: bool,
    names: std::collections::BTreeSet<String>,
}
impl TypedTargets {
    pub(super) fn register(&mut self, clause: &super::Clause) {
        if !clause.body.iter().any(|r|matches!(r.first(),Some(Atom(s)) if matches!(s.as_str(),"type"|"callback_effect"|"callback_row"))) { return; }
        for row in &clause.body {
            if let [Atom(predicate), Atom(key)] = row.as_slice()
                && predicate == "call"
                && !key.starts_with('?')
            {
                self.names.insert(key.clone());
                return;
            }
        }
        self.all = true;
    }
}
impl Rules {
    pub(crate) fn typed_calls(&self, key: &str) -> bool {
        self.typed_targets.all || self.typed_targets.names.contains(key)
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
        if ![
            "call",
            "literal",
            "integer",
            "type",
            "arity",
            "callback_effect",
            "callback_row",
        ]
        .iter()
        .any(|k| self.needs.contains(*k))
        {
            return Ok(model);
        }
        let input = observations(key, args, typed);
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
            let names = self.types.get(m.text()?).unwrap_or(&empty);
            let source = s.text()?.trim();
            let Fn(sig) = signature::contract::value(source, names, &[])? else {
                return Err("a rule signature requires a callable type".into());
            };
            let sig = *sig;
            if model.signature.replace(sig).is_some() {
                return Err("ambiguous signature".into());
            }
        }
        model.result = unique_result(&self.operators, &db, names)?;
        model.modeled = db.rows("recognize").next().is_some()
            || model.result.is_some()
            || model.signature.is_some();
        Ok(model)
    }

    // Class methods have their own observations. A function of the same
    // qualified name can have different argument and result conventions.
    pub(crate) fn class_result(
        &self,
        class: &str,
        method: &str,
        arity: usize,
        names: &Names,
    ) -> Result<Option<Ty>> {
        if !self.needs.contains("class_call") {
            return Ok(None);
        }
        let db = self.evaluate(vec![vec![
            "class_call".into(),
            class.into(),
            method.into(),
            Atom(arity.to_string()),
        ]])?;
        if let Some([msg]) = db.rows("reject").next() {
            return Err(msg.text()?.into());
        }
        unique_result(&self.operators, &db, names)
    }
}

fn unique_result(
    operators: &crate::types::reduction::Operators,
    db: &super::Database,
    names: &Names,
) -> Result<Option<Ty>> {
    let mut result = None;
    for row in db.rows("result") {
        let [t] = row else {
            return Err("bad result conclusion".into());
        };
        if result
            .replace(super::operators::result(operators, t, names)?)
            .is_some()
        {
            return Err("ambiguous result".into());
        }
    }
    Ok(result)
}

fn observations(key: &str, args: &[Expr<'_>], typed: Option<&[(Expr<'_>, Ty)]>) -> Vec<super::Row> {
    let mut input = vec![vec!["call".into(), key.into()]];
    if !args
        .iter()
        .any(|a| matches!(a.kind(), "array" | "hash" | "list_expression"))
    {
        input.push(vec!["arity".into(), Atom(args.len().to_string())]);
        for (i, &arg) in args.iter().enumerate() {
            if let Some(s) = literal(arg) {
                input.push(vec!["literal".into(), Atom(i.to_string()), s.into()])
            } else if let Some(n) = crate::syntax::decimal_offset(arg.text()) {
                input.push(vec![
                    "integer".into(),
                    Atom(i.to_string()),
                    Atom(n.to_string()),
                ]);
            }
        }
        if let Some(typed) = typed {
            for (i, (_, t)) in typed.iter().enumerate() {
                if let Fn(sig) = t
                    && let Some(row) = &sig.effects
                {
                    input.push(vec![
                        "callback_row".into(),
                        Atom(i.to_string()),
                        encode(&EffectSet(row.clone())),
                    ]);
                    for label in &row.labels {
                        input.push(vec![
                            "callback_effect".into(),
                            Atom(i.to_string()),
                            Atom(label.clone()),
                        ]);
                    }
                }
                if !matches!(t, Unknown | Void | Never) {
                    input.push(vec!["type".into(), Atom(i.to_string()), encode(t)])
                }
            }
        }
    }

    input
}

impl Rules {
    /// Additive effects have their own interface. A provider cannot erase
    /// effects already established by a signature or a Perl primitive.
    pub(crate) fn emissions(
        &self,
        key: &str,
        args: &[Expr<'_>],
        typed: &[(Expr<'_>, Ty)],
    ) -> Result<Vec<(String, Vec<super::Step>)>> {
        if !self.emits {
            return Ok(vec![]);
        }
        let db = self.evaluate(observations(key, args, Some(typed)))?;
        let mut result = vec![];
        for row in db.rows("emits") {
            let label = row[0].text()?;
            let declaration = vec!["effect".into(), label.into()];
            if !crate::stdlib::policy::ambient(label) && !self.base.contains(&declaration) {
                return Err(format!("undeclared emitted effect {label}"));
            }
            let proof = db.proof(&vec!["emits".into(), label.into()])?;
            result.push((label.to_owned(), proof));
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_distinguish_named_types_from_object_instances() {
        let names = Names::default();
        for ty in [Named("Cart::Line".into()), Object("Cart::Line".into())] {
            assert_eq!(decode(&encode(&ty), &names).unwrap(), ty);
        }
        for name in ["", "Cart::::Line", "bad-name"] {
            let term = List(vec!["instance".into(), name.into()]);
            assert!(decode(&term, &names).is_err());
        }
    }
}

//! Translate source observations into ordinary typed bindings. One isolated
//! context per statement prevents accidental joins between unrelated sites.
use super::{Result, Rules, Term, Term::*, identifier};
use crate::{
    Location, Report,
    extension::literal,
    index::{Function, Index},
    syntax::Expr,
    types::{Fields, Names, Sig, Ty, Ty::*},
};
use std::collections::{BTreeMap, BTreeSet};

fn value(n: Expr<'_>, depth: u8) -> Term {
    if let Some(s) = literal(n) {
        return List(vec!["str".into(), s.into()]);
    }
    if n.kind() == "number" {
        return List(vec!["number".into(), n.text().into()]);
    }
    if depth < 8 && !n.get("function").is_empty() {
        let mut parts = vec!["apply".into(), n.get("function").into()];
        if let Some(args) = n.field("arguments") {
            parts.extend(args.list().into_iter().map(|a| value(a, depth + 1)))
        }
        return List(parts);
    }
    List(vec!["opaque".into(), n.kind().into()])
}
fn observations(
    offsets: &BTreeSet<usize>,
    pkg: &str,
    modules: &BTreeSet<&str>,
    name: &str,
    args: &[Expr<'_>],
) -> Vec<Vec<Term>> {
    let mut facts = vec![vec!["declaration".into(), pkg.into(), name.into()]];
    for m in modules {
        facts.push(vec!["use".into(), (*m).into()]);
    }
    for (i, n) in args.iter().enumerate() {
        facts.push(vec!["arg".into(), Atom(i.to_string()), value(*n, 0)])
    }
    // A canonical list of literal key/value pairs allows exact order-independent
    // matching. Project only the suffixes requested by the loaded program.
    for &start in offsets {
        let Some(tail) = args.get(start..) else {
            continue;
        };
        let flat = tail.iter().flat_map(|n| n.list()).collect::<Vec<_>>();
        if flat.len() % 2 != 0 {
            continue;
        }
        let mut map = BTreeMap::new();
        if flat.as_chunks::<2>().0.iter().all(|pair| {
            literal(pair[0]).is_some_and(|k| map.insert(k, value(pair[1], 0)).is_none())
        }) {
            let pairs = map
                .into_iter()
                .map(|(k, v)| List(vec![k.into(), v]))
                .collect();
            facts.push(vec!["pairs".into(), Atom(start.to_string()), List(pairs)])
        }
    }
    facts
}

fn function(def: Location, args: Vec<Ty>, ret: Ty, minimum: usize) -> Function {
    Function {
        demands: Default::default(),
        result_source: None,
        returns_digits: false,
        generated: None,
        instance: None,
        widened: false,
        mutates: Default::default(),
        def,
        minimum,
        parameters: vec![],
        variadic: false,
        annotated: true,
        explicit_effects: false,
        sig: Sig {
            implicit_args: false,
            requires: vec![],
            args,
            ret,
            vars: vec![],
            effects: None,
        },
    }
}
type NamedParams = BTreeMap<String, (Location, Fields, Ty)>;
fn apply(
    db: &super::Database,
    path: &str,
    pkg: &str,
    args: &[Expr<'_>],
    names: &Names,
    idx: &mut Index,
    params: &mut NamedParams,
) -> Result<bool> {
    // Commit a declaration only if all its conclusions are valid.
    let mut bindings = Index::new();
    let mut additions = NamedParams::new();
    for row in db.rows("define") {
        let [name, List(types), ret, min, source] = row else {
            return Err("bad define conclusion".into());
        };
        let name = name.text()?;
        let minimum = min
            .text()?
            .parse::<usize>()
            .map_err(|_| "bad minimum arity")?;
        let at = source
            .text()?
            .parse::<usize>()
            .map_err(|_| "bad source index")?;
        let Some(origin) = args.get(at) else {
            return Err("missing source argument".into());
        };
        if !identifier(name) || minimum > types.len() {
            return Err("invalid generated binding".into());
        }
        let def = Location {
            file: path.into(),
            span: origin.span(),
        };
        let types = types
            .iter()
            .map(|t| super::calls::decode(t, names))
            .collect::<Result<Vec<_>>>()?;
        let id = format!("{pkg}::{name}");
        if idx.contains_key(&id) || bindings.contains_key(&id) {
            return Err(format!("duplicate binding {id}"));
        }
        bindings.insert(
            id,
            function(def, types, super::calls::decode(ret, names)?, minimum),
        );
    }
    for row in db.rows("parameter") {
        let [name, key, t, mode, ret, source] = row else {
            return Err("bad parameter conclusion".into());
        };
        let (name, key) = (name.text()?, key.text()?);
        if !identifier(name) || !identifier(key) {
            return Err("invalid parameter name".into());
        }
        let at = source
            .text()?
            .parse::<usize>()
            .map_err(|_| "bad parameter origin")?;
        let def = Location {
            file: path.into(),
            span: args.get(at).ok_or("missing source argument")?.span(),
        };
        let optional = match mode.text()? {
            "optional" => true,
            "required" => false,
            _ => return Err("invalid parameter mode".into()),
        };
        let ret = super::calls::decode(ret, names)?;
        let id = format!("{pkg}::{name}");
        if params
            .get(&id)
            .is_some_and(|(_, fields, ty)| *ty != ret || fields.contains_key(key))
        {
            return Err(format!("conflicting declaration of {name}"));
        }
        let (_, fields, expected) = additions
            .entry(id)
            .or_insert_with(|| (def, Fields::new(), ret.clone()));
        if *expected != ret
            || fields
                .insert(key.into(), (super::calls::decode(t, names)?, optional))
                .is_some()
        {
            return Err(format!("conflicting declaration of {name}"));
        }
    }
    let matched = !bindings.is_empty() || !additions.is_empty();
    idx.extend(bindings);
    for (id, (def, fields, ret)) in additions {
        params
            .entry(id)
            .or_insert_with(|| (def, Fields::new(), ret))
            .1
            .extend(fields);
    }
    Ok(matched)
}
pub(crate) fn project(
    rules: &Rules,
    path: &str,
    root: Expr<'_>,
    names: &Names,
    idx: &mut Index,
    out: &mut Report,
) -> BTreeSet<usize> {
    let mut consumed = BTreeSet::new();
    if !["declaration", "arg", "use", "pairs"]
        .iter()
        .any(|k| rules.needs.contains(*k))
    {
        return consumed;
    }
    let mut pkg = "main";
    let mut modules = BTreeSet::new();
    let mut params = NamedParams::new();
    for n in root.children() {
        match n.kind() {
            "package_statement" => {
                pkg = n.get("name");
                modules.clear();
            }
            "use_statement" => {
                modules.insert(n.get("module"));
            }
            "expression_statement" if !n.declaration() => {
                let Some(call) = n.first().filter(|x| !x.get("function").is_empty()) else {
                    continue;
                };
                let args = call.field("arguments").map(Expr::list).unwrap_or_default();
                let input =
                    observations(&rules.offsets, pkg, &modules, call.get("function"), &args);
                let result = rules.evaluate(input).and_then(|db| {
                    if let Some(row) = db.rows("reject").next() {
                        return Err(format!("rejected: {row:?}"));
                    }
                    let matched = apply(&db, path, pkg, &args, names, idx, &mut params)?;
                    if !matched && db.rows("recognize").next().is_some() {
                        out.emit(call.span(), "Unchecked", "no matching declaration rule");
                        return Ok(true);
                    }
                    Ok(matched)
                });
                match result {
                    Ok(false) => continue,
                    Err(e) => out.emit(call.span(), "InvalidDerivation", e),
                    Ok(true) => {}
                }
                consumed.insert(call.span().start);
            }
            _ => {}
        }
    }
    for (id, (def, fields, ret)) in params {
        idx.insert(
            format!("#named:{id}"),
            function(def, vec![Record(fields)], ret, 1),
        );
    }
    consumed
}

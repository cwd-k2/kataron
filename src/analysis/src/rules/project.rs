//! Translate source observations into ordinary typed bindings. One isolated
//! context per statement prevents accidental joins between unrelated sites.
use super::{
    Result, Rules,
    Term::List,
    identifier,
    observations::{Imports, declaration},
};
use crate::{
    Location, Report,
    index::{Function, Index},
    source::qualify,
    syntax::Expr,
    types::{Fields, Names, Sig, Ty, Ty::*},
};
use std::collections::{BTreeMap, BTreeSet};

fn function(def: Location, args: Vec<Ty>, ret: Ty, minimum: usize) -> Function {
    Function {
        demands: Default::default(),
        result_source: None,
        numeric_result: Default::default(),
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
// A rule may identify the declaring package by name without knowing
// its type parameters. Use the same identity as a source declaration.
fn local_instance(ty: Ty, pkg: &str, names: &Names) -> Ty {
    if matches!(&ty, Named(name) if name==pkg)
        && let Some(class) = names.get("__PACKAGE__")
    {
        return class.body.clone();
    }
    ty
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
            .map(|t| super::calls::decode(t, names).map(|t| local_instance(t, pkg, names)))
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
        let ret = local_instance(super::calls::decode(ret, names)?, pkg, names);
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
    statements: &[(&str, Expr<'_>)],
    names: &BTreeMap<String, Names>,
    idx: &mut Index,
    out: &mut Report,
) -> (BTreeSet<usize>, Vec<crate::Span>) {
    let mut consumed = BTreeSet::new();
    let mut pending = vec![];
    if !["declaration", "arg", "use", "imported", "pairs"]
        .iter()
        .any(|k| rules.needs.contains(*k))
    {
        return (consumed, pending);
    }
    let locals = statements
        .iter()
        .filter(|(_, n)| n.kind() == "subroutine_declaration_statement")
        .map(|(pkg, n)| qualify(pkg, n.get("name")))
        .collect();
    let mut imports = BTreeMap::<&str, Imports>::new();
    let mut params = NamedParams::new();
    for &(pkg, n) in statements {
        match n.kind() {
            "use_statement" => imports.entry(pkg).or_default().observe(n),
            "expression_statement" if !n.declaration() => {
                let Some(call) = n.first().filter(|x| !x.get("function").is_empty()) else {
                    continue;
                };
                let args = call.field("arguments").map(Expr::list).unwrap_or_default();
                let input = declaration(
                    rules,
                    pkg,
                    imports.entry(pkg).or_default().facts(pkg, &locals),
                    call.get("function"),
                    &args,
                );
                let result = rules.evaluate(input).and_then(|db| {
                    if let Some(row) = db.rows("reject").next() {
                        return Err(format!("rejected: {row:?}"));
                    }
                    let matched = apply(&db, path, pkg, &args, &names[pkg], idx, &mut params)?;
                    if !matched && db.rows("recognize").next().is_some() {
                        // A built-in declaration can still describe this call.
                        pending.push(call.span());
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
        let mut binding = function(def, vec![Record(fields)], ret, 1);
        if id
            .rsplit_once("::")
            .is_some_and(|(_, method)| method == crate::stdlib::dispatch::DISPATCH.constructor)
            && binding.sig.ret.class_name().is_some()
        {
            binding.generated = Some(crate::index::Accessor::Constructor);
        }
        idx.insert(crate::index::MemberKey::Named(&id).key(), binding);
    }
    (consumed, pending)
}

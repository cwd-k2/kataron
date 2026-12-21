//! Lower a matched declaration to method signatures and named constructor arguments.
use super::{Field, Rules, identifier, qualified};
use crate::{
    Location, Report,
    extension::literal,
    index::{Function, Index},
    signature,
    syntax::Expr,
    types::{Bindings, Fields, Sig, Ty, Ty::*},
};
use std::collections::{BTreeMap, BTreeSet};

impl Field {
    pub(super) fn validate(&self) -> Result<(), String> {
        let keys = [&self.type_key, &self.access_key, &self.required_key];
        if !identifier(&self.constructor)
            || keys.iter().any(|s| !identifier(s))
            || keys.into_iter().collect::<BTreeSet<_>>().len() != 3
            || self.read == self.write
            || self.wrapper.as_ref().is_some_and(|w| !qualified(w))
            || (self.wrapper.is_none() && self.literals.is_empty())
        {
            return Err(format!("invalid field rule {}::{}", self.module, self.name));
        }
        Ok(())
    }
    fn parse<'a>(
        &self,
        n: Expr<'a>,
        names: &Bindings,
    ) -> Result<(Expr<'a>, &'a str, Ty, bool, bool), String> {
        let args = n.field("arguments").map(Expr::list).unwrap_or_default();
        let (key, opts) = args.split_first().ok_or("missing field")?;
        let name = literal(*key)
            .filter(|s| identifier(s))
            .ok_or("dynamic field name")?;
        let options = opts.iter().flat_map(|n| n.list()).collect::<Vec<_>>();
        if options.len() % 2 != 0 {
            return Err("dynamic field options".into());
        }
        let mut config = BTreeMap::new();
        for pair in options.chunks_exact(2) {
            let k = literal(pair[0]).ok_or("dynamic option")?;
            if ![&self.access_key, &self.required_key, &self.type_key]
                .iter()
                .any(|s| *s == k)
                || config.insert(k, pair[1]).is_some()
            {
                return Err(format!("cannot infer option {k} for {name}"));
            }
        }
        let rw = match config
            .get(self.access_key.as_str())
            .copied()
            .and_then(literal)
        {
            Some(s) if s == self.read => false,
            Some(s) if s == self.write => true,
            _ => return Err(format!("unknown access mode for {name}")),
        };
        let required = match config.get(self.required_key.as_str()).map(|n| n.text()) {
            None | Some("0") => false,
            Some("1") => true,
            _ => return Err("dynamic required flag".into()),
        };
        let value = *config
            .get(self.type_key.as_str())
            .ok_or("missing field constraint")?;
        let raw = if self.wrapper.as_deref() == Some(value.get("function")) {
            value
                .field("arguments")
                .and_then(literal)
                .ok_or("expected a literal type")?
        } else {
            literal(value)
                .and_then(|s| self.literals.get(s))
                .ok_or_else(|| format!("opaque {} constraint for {name}", self.module))?
        };
        let t = signature::value(raw, names)?;
        if t == Void {
            return Err("Void field".into());
        }
        Ok((*key, name, t, rw, required))
    }
}
fn method(def: Location, args: Vec<Ty>, ret: Ty) -> Function {
    Function {
        def,
        minimum: 1,
        annotated: true,
        explicit_effects: false,
        sig: Sig {
            args,
            ret,
            vars: vec![],
            effects: None,
        },
    }
}
pub(crate) fn project(
    rules: &Rules,
    path: &str,
    root: Expr<'_>,
    names: &Bindings,
    idx: &mut Index,
    out: &mut Report,
) -> BTreeSet<usize> {
    let mut pkg = "main";
    let mut active = BTreeMap::new();
    let mut consumed = BTreeSet::new();
    let mut classes = BTreeMap::<(&str, &str), (Location, Fields)>::new();
    for n in root.children() {
        match n.kind() {
            "package_statement" => {
                pkg = n.get("name");
                active.clear();
            }
            "use_statement" => {
                if let Some(fields) = rules.fields.get(n.get("module")) {
                    for (name, rule) in fields {
                        if active
                            .insert(name.as_str(), rule)
                            .is_some_and(|prev| prev != rule)
                        {
                            out.emit(
                                n.span(),
                                "AmbiguousRule",
                                format!("multiple rules for {name}"),
                            )
                        }
                    }
                }
            }
            "expression_statement" => {
                let Some(call) = n.first() else { continue };
                let Some(rule) = active.get(call.get("function")) else {
                    continue;
                };
                consumed.insert(call.span().start);
                let (key, name, t, rw, required) = match rule.parse(call, names) {
                    Ok(a) => a,
                    Err(e) => {
                        out.emit(call.span(), "Unchecked", e);
                        continue;
                    }
                };
                let def = Location {
                    file: path.into(),
                    span: key.span(),
                };
                let (_, fields) = classes
                    .entry((pkg, &rule.constructor))
                    .or_insert_with(|| (def.clone(), Fields::new()));
                fields.insert(name.into(), (t.clone(), !required));
                let mut args = vec![Named(pkg.into())];
                if rw {
                    args.push(t.clone())
                }
                let ret = if required { t } else { t.nullable() };
                let id = format!("{pkg}::{name}");
                if idx.insert(id.clone(), method(def, args, ret)).is_some() {
                    out.emit(
                        key.span(),
                        "DuplicateDefinition",
                        format!("duplicate accessor {id}"),
                    );
                }
            }
            _ => {}
        }
    }
    for ((pkg, ctor), (def, fields)) in classes {
        idx.insert(
            format!("#factory:{pkg}::{ctor}"),
            method(def, vec![Record(fields)], Named(pkg.into())),
        );
    }
    consumed
}

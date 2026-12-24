//! Resolve declarations before analyzing subroutine bodies.
use super::*;
pub(super) fn collect(
    path: &str,
    pkg: &str,
    n: Expr<'_>,
    names: &mut Names,
    idx: &mut Index,
    out: &mut Report,
) {
    let Some((kind, key, name, raw)) = named_type(n) else {
        out.emit(
            n.span(),
            "InvalidType",
            "expected Name = Type and a predicate for refine",
        );
        return;
    };
    let id = qualify(pkg, name);
    let def = Location {
        file: path.into(),
        span: key.span(),
    };
    if kind == "type" {
        let result = header(key, names).and_then(|(name, params)| {
            let body = signature::scoped_value(raw, names, &params)?;
            Ok((
                name,
                Definition {
                    params,
                    body,
                    requires: vec![],
                },
            ))
        });
        match result {
            Ok((name, def)) => {
                names.insert(name, def);
            }
            Err(e) => out.emit(n.span(), "InvalidType", e),
        }
        return;
    }
    if !extension::valid_name(name) || names.contains_key(name) {
        out.emit(
            key.span(),
            "InvalidType",
            format!("invalid or duplicate type {name}"),
        );
        return;
    }
    match signature::value(raw, names) {
        Ok(base) if kind == "refine" => {
            if !matches!(base, Int | Num | Bool | Str | Refined(..)) {
                out.emit(n.span(), "InvalidType", "refine requires a scalar base");
                return;
            }
            // The constructor checks every predicate up to the primitive base.
            let mut input = &base;
            let mut depth = 1;
            while let Refined(_, parent) = input {
                input = parent;
                depth += 1;
            }
            if depth > 48 {
                out.emit(n.span(), "InvalidType", "refinement nesting limit");
                return;
            }
            let input = input.clone();
            let ret = Refined(id.clone(), Box::new(base));
            names.insert(name.into(), ret.clone().into());
            let sig = Sig {
                requires: vec![],
                vars: vec![],
                args: vec![input],
                ret,
                effects: None,
            };
            if idx
                .insert(
                    id.clone(),
                    Function {
                        mutates: Default::default(),
                        def,
                        sig,
                        parameters: vec![],
                        variadic: false,
                        minimum: 1,
                        annotated: true,
                        explicit_effects: false,
                    },
                )
                .is_some()
            {
                out.emit(
                    key.span(),
                    "DuplicateDefinition",
                    format!("duplicate constructor {id}"),
                );
            }
        }
        Ok(t) => {
            let ret = Named(id.clone());
            names.insert(name.into(), ret.clone().into());
            idx.insert(
                format!("{id}::unwrap"),
                Function {
                    mutates: Default::default(),
                    def: def.clone(),
                    parameters: vec![],
                    variadic: false,
                    minimum: 1,
                    annotated: true,
                    explicit_effects: true,
                    sig: Sig {
                        requires: vec![],
                        vars: vec![],
                        args: vec![ret.clone()],
                        ret: t.clone(),
                        effects: Some(Default::default()),
                    },
                },
            );
            idx.insert(
                id,
                Function {
                    mutates: Default::default(),
                    def,
                    parameters: vec![],
                    variadic: false,
                    minimum: 1,
                    annotated: true,
                    explicit_effects: true,
                    sig: Sig {
                        requires: vec![],
                        vars: vec![],
                        args: vec![t],
                        ret,
                        effects: Some(Default::default()),
                    },
                },
            );
        }
        Err(e) => out.emit(n.span(), "InvalidType", e),
    }
}
fn named_type(node: Expr<'_>) -> Option<(&str, Expr<'_>, &str, &str)> {
    if !matches!(node.get("function"), "type" | "newtype" | "refine") {
        return None;
    }
    let pair = node.field("arguments")?.list();
    let (key, value) = match pair.as_slice() {
        [k, v] if node.get("function") != "refine" => (k, v),
        [k, v, pred]
            if node.get("function") == "refine"
                && matches!(
                    pred.kind(),
                    "anonymous_subroutine_expression" | "refgen_expression"
                ) =>
        {
            (k, v)
        }
        _ => return None,
    };
    Some((
        node.get("function"),
        *key,
        extension::literal(*key)?,
        extension::literal(*value)?,
    ))
}

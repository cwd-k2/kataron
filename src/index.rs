use crate::{
    Location, Report, extension, signature,
    syntax::Expr,
    types::{Bindings, Sig, Ty::*},
};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Function {
    pub def: Location,
    pub sig: Sig,
    pub minimum: usize,
    pub variadic: bool,
    pub annotated: bool,
    pub explicit_effects: bool,
}
pub(crate) type Index = BTreeMap<String, Function>;
pub(crate) fn qualify(pkg: &str, name: &str) -> String {
    if name.contains("::") {
        name.into()
    } else {
        format!("{pkg}::{name}")
    }
}
pub(crate) fn params(node: Expr<'_>) -> Vec<Expr<'_>> {
    node.child("signature")
        .map(|n| n.children())
        .unwrap_or_default()
}
pub(crate) fn named_type<'a>(node: Expr<'a>) -> Option<(&'a str, Expr<'a>, &'a str)> {
    if !matches!(
        node.get("function"),
        "type" | "newtype" | "declare" | "refine"
    ) {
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
    extension::literal(*key)?;
    Some((node.get("function"), *key, extension::literal(*value)?))
}
pub(crate) fn is_definition(n: Expr<'_>) -> bool {
    matches!(
        n.get("function"),
        "data" | "newtype" | "type" | "declare" | "refine" | "assert_subtype"
    )
}
pub(crate) fn declarations<'a>(root: Expr<'a>) -> Vec<(&'a str, Expr<'a>)> {
    let mut pkg = "main";
    let mut out = vec![];
    for n in root.children() {
        match n.kind() {
            "package_statement" => pkg = n.get("name"),
            "subroutine_declaration_statement" => out.push((pkg, n)),
            "phaser_statement" if n.text().starts_with("BEGIN") => {
                if let Some(b) = n.child("block") {
                    for s in b.children() {
                        if let Some(c) = s.first() {
                            if is_definition(c) {
                                out.push((pkg, c))
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}
pub(crate) struct Scope<'a> {
    pub names: Bindings,
    pub projected: std::collections::BTreeSet<usize>,
    pub rules: &'a crate::rules::Rules,
}
pub(crate) fn collect<'a>(
    path: &str,
    root: Expr<'_>,
    idx: &mut Index,
    out: &mut Report,
    libs: &extension::Libraries,
    rules: &'a crate::rules::Rules,
) -> Scope<'a> {
    root.report_errors(out);
    let items = declarations(root);
    crate::obligation::check_claim_positions(root, out);
    let mut names = extension::imports(root, libs, out);
    rules.imports(root, &mut names, out);
    for &(pkg, n) in &items {
        if !is_definition(n) {
            continue;
        }
        if n.get("function") == "assert_subtype" {
            crate::obligation::claim(n, &names, out);
            continue;
        }
        if n.get("function") == "data" {
            let args = n.field("arguments").map(Expr::list).unwrap_or_default();
            if args.len() < 3 || args.len() % 2 == 0 {
                out.emit(
                    n.span(),
                    "InvalidType",
                    "data needs a name and constructor pairs",
                );
                continue;
            }
            let name = args[0].text().trim_matches(['\'', '"']);
            if !extension::valid_name(name) || names.contains_key(name) {
                out.emit(
                    args[0].span(),
                    "InvalidType",
                    format!("invalid or duplicate type {name}"),
                );
                continue;
            }
            let ty = Named(qualify(pkg, name));
            names.insert(name.into(), ty.clone());
            for pair in args[1..].chunks_exact(2) {
                let tag = pair[0].text().trim_matches(['\'', '"']);
                if !tag.starts_with(|c: char| c.is_ascii_uppercase())
                    || !tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    out.emit(pair[0].span(), "InvalidType", "invalid constructor name");
                    continue;
                }
                let raw = pair[1].text().trim_matches(['\'', '"']);
                let params = if raw == "()" {
                    vec![]
                } else {
                    match signature::value(raw, &names) {
                        Ok(t) => vec![t],
                        Err(e) => {
                            out.emit(pair[1].span(), "InvalidType", e);
                            continue;
                        }
                    }
                };
                let constructor = Function {
                    def: Location {
                        file: path.into(),
                        span: pair[0].span(),
                    },
                    variadic: false,
                    minimum: params.len(),
                    annotated: true,
                    explicit_effects: true,
                    sig: Sig {
                        vars: vec![],
                        args: params,
                        ret: ty.clone(),
                        effects: Some(Default::default()),
                    },
                };
                let id = qualify(pkg, tag);
                if idx.insert(id.clone(), constructor.clone()).is_some() {
                    out.emit(
                        pair[0].span(),
                        "DuplicateDefinition",
                        format!("duplicate constructor {tag}"),
                    )
                }
                idx.insert(format!("#{}::{tag}", ty), constructor);
            }
            continue;
        }
        let Some((kind, key, raw)) = named_type(n) else {
            out.emit(n.span(), "Unchecked", "dynamic type declaration");
            continue;
        };
        let name = key.text().trim_matches(['\'', '"']);
        let id = qualify(pkg, name);
        let def = Location {
            file: path.into(),
            span: key.span(),
        };
        if kind == "declare" {
            match signature::signature(raw, &names) {
                Ok(sig) => {
                    idx.entry(id).or_insert(Function {
                        def,
                        variadic: false,
                        minimum: sig.args.len(),
                        sig,
                        annotated: true,
                        explicit_effects: true,
                    });
                }
                Err(e) => out.emit(n.span(), "InvalidSignature", e),
            }
            continue;
        }
        if !extension::valid_name(name) || names.contains_key(name) {
            out.emit(
                key.span(),
                "InvalidType",
                format!("invalid or duplicate type {name}"),
            );
            continue;
        }
        match signature::value(raw, &names) {
            Ok(base) if kind == "refine" => {
                if !matches!(base, Int | Num | Bool | Str | Refined(..)) {
                    out.emit(n.span(), "InvalidType", "refine requires a scalar base");
                    continue;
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
                    continue;
                }
                let input = input.clone();
                let ret = Refined(id.clone(), Box::new(base));
                names.insert(name.into(), ret.clone());
                let sig = Sig {
                    vars: vec![],
                    args: vec![input],
                    ret,
                    effects: None,
                };
                if idx
                    .insert(
                        id.clone(),
                        Function {
                            def,
                            sig,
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
            Ok(t) if kind == "type" => {
                names.insert(name.into(), t);
            }
            Ok(t) => {
                let ret = Named(id.clone());
                names.insert(name.into(), ret.clone());
                idx.insert(
                    format!("{id}::unwrap"),
                    Function {
                        def: def.clone(),
                        variadic: false,
                        minimum: 1,
                        annotated: true,
                        explicit_effects: true,
                        sig: Sig {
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
                        def,
                        variadic: false,
                        minimum: 1,
                        annotated: true,
                        explicit_effects: true,
                        sig: Sig {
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
    let projected = crate::rules::project(rules, path, root, &names, idx, out);
    for (pkg, n) in items {
        let Some(name) = n.field("name") else {
            continue;
        };
        let ps = params(n);
        let minimum = ps
            .iter()
            .filter(|p| p.kind() == "mandatory_parameter")
            .count();
        let ann = n.annotation(out);
        if ann.is_some_and(|a| a.get("name") != "T") {
            out.emit(
                ann.unwrap().span(),
                "InvalidSignature",
                "replace the old signature with :T(...)",
            );
            continue;
        }
        let sig = match ann.map(|a| signature::signature(a.get("value"), &names)) {
            Some(Ok(sig)) => {
                if ps.len() != sig.args.len() {
                    out.emit(
                        name.span(),
                        "SignatureArity",
                        format!("{} parameter(s), {} annotated", ps.len(), sig.args.len()),
                    )
                }
                sig
            }
            Some(Err(e)) => {
                out.emit(ann.unwrap().span(), "InvalidSignature", e);
                continue;
            }
            None => Sig {
                vars: vec![],
                args: vec![Unknown; ps.len()],
                ret: Unknown,
                effects: None,
            },
        };
        let id = qualify(pkg, name.text());
        let def = Location {
            file: path.into(),
            span: name.span(),
        };
        if idx
            .insert(
                id.clone(),
                Function {
                    def,
                    explicit_effects: sig.effects.is_some(),
                    sig,
                    minimum,
                    variadic: ps.last().is_some_and(|p| p.kind() == "slurpy_parameter")
                        && ann.is_none(),
                    annotated: ann.is_some(),
                },
            )
            .is_some()
        {
            out.emit(
                name.span(),
                "DuplicateDefinition",
                format!("duplicate definition of {id}"),
            )
        }
    }
    Scope {
        names,
        projected,
        rules,
    }
}

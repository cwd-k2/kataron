use crate::{
    Location, Report, signature,
    syntax::Expr,
    types::{Bindings, Sig, Ty::*},
};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Function {
    pub def: Location,
    pub sig: Sig,
    pub minimum: usize,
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
    if !matches!(node.get("function"), "typedef" | "newtype" | "declare") {
        return None;
    }
    let pair = node.field("arguments")?.list();
    let [key, value] = pair.as_slice() else {
        return None;
    };
    let text = value.text();
    if !matches!(
        value.kind(),
        "string_literal" | "interpolated_string_literal"
    ) || text.len() < 2
    {
        return None;
    }
    Some((node.get("function"), *key, &text[1..text.len() - 1]))
}
pub(crate) fn is_definition(n: Expr<'_>) -> bool {
    matches!(
        n.get("function"),
        "datatype" | "newtype" | "typedef" | "declare"
    )
}
pub(crate) fn declarations<'a>(root: Expr<'a>) -> Vec<(&'a str, Expr<'a>)> {
    let mut pkg = "main";
    let mut out = vec![];
    for n in root.children() {
        match n.kind() {
            "package_statement" => pkg = n.get("name"),
            "subroutine_declaration_statement" => out.push((pkg, n)),
            "phaser_statement" => {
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
            "expression_statement" => {
                if let Some(c) = n.first() {
                    if is_definition(c) {
                        out.push((pkg, c))
                    }
                }
            }
            _ => {}
        }
    }
    out
}
pub(crate) fn collect(path: &str, root: Expr<'_>, idx: &mut Index, out: &mut Report) -> Bindings {
    root.report_errors(out);
    let items = declarations(root);
    let mut names = Bindings::new();
    for &(pkg, n) in &items {
        if !is_definition(n) {
            continue;
        }
        if n.get("function") == "datatype" {
            let args = n.field("arguments").map(Expr::list).unwrap_or_default();
            if args.len() < 3 || args.len() % 2 == 0 {
                out.emit(
                    n.span(),
                    "InvalidType",
                    "datatype needs a name and constructor pairs",
                );
                continue;
            }
            let name = args[0].text().trim_matches(['\'', '"']);
            let ty = Named(qualify(pkg, name));
            names.insert(name.into(), ty.clone());
            for pair in args[1..].chunks_exact(2) {
                let tag = pair[0].text().trim_matches(['\'', '"']);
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
        match signature::value(raw, &names) {
            Ok(t) if kind == "typedef" => {
                names.insert(name.into(), t);
            }
            Ok(t) => {
                let ret = Named(id.clone());
                names.insert(name.into(), ret.clone());
                idx.insert(
                    format!("{id}::coerce"),
                    Function {
                        def: def.clone(),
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
    for (pkg, n) in items {
        let Some(name) = n.field("name") else {
            continue;
        };
        let ps = params(n);
        let minimum = ps
            .iter()
            .filter(|p| p.kind() == "mandatory_parameter")
            .count();
        let ann = n.annotation();
        if ann.is_some_and(|a| a.get("name") == "sig") {
            out.emit(
                ann.unwrap().span(),
                "InvalidSignature",
                "use :Sig with the new signature grammar",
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
    names
}

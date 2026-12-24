//! Register the family once and a polymorphic signature per constructor.
use super::*;
pub(super) fn collect(
    path: &str,
    pkg: &str,
    n: Expr<'_>,
    names: &mut Names,
    idx: &mut Index,
    out: &mut Report,
) {
    let args = n.field("arguments").map(Expr::list).unwrap_or_default();
    if args.len() < 2 {
        out.emit(
            n.span(),
            "InvalidType",
            "expected data Name = Constructor(type) | Other",
        );
        return;
    }
    let (name, params) = match header(args[0], names) {
        Ok(pair) => pair,
        Err(e) => {
            out.emit(args[0].span(), "InvalidType", e);
            return;
        }
    };
    let variants = args[1..]
        .iter()
        .map(|arg| (arg.span(), extension::literal(*arg).unwrap_or("").trim()))
        .collect();
    register(
        (path, pkg),
        (name, params),
        variants,
        false,
        names,
        idx,
        out,
    );
}
pub(super) fn register(
    (path, pkg): (&str, &str),
    (name, params): (String, Vec<String>),
    variants: Vec<(crate::Span, &str)>,
    modern: bool,
    names: &mut Names,
    idx: &mut Index,
    out: &mut Report,
) {
    let id = qualify(pkg, &name);
    let ty = if params.is_empty() {
        Named(id.clone())
    } else {
        Data(
            id.clone(),
            params.iter().map(|v| Some(Var(v.clone()))).collect(),
        )
    };
    names.insert(
        name.clone(),
        Definition {
            requires: vec![],
            params: params.clone(),
            body: ty.clone(),
        },
    );
    for (site, text) in variants {
        let (tag, raw) = match text.split_once('(') {
            None => (text, "()"),
            Some((name, rest)) => (name.trim_end(), rest.strip_suffix(')').unwrap_or("").trim()),
        };
        let start = site.start;
        let span = start..start + tag.len();
        if !tag.starts_with(|c: char| c.is_ascii_uppercase())
            || !tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            out.emit(span.clone(), "InvalidType", "invalid constructor name");
            continue;
        }
        let payload = if raw == "()" {
            vec![]
        } else {
            match if modern {
                signature::contract::value(raw, names, &params)
            } else {
                signature::scoped_value(raw, names, &params)
            } {
                Ok(t) => vec![t],
                Err(e) => {
                    out.emit(site, "InvalidType", e);
                    continue;
                }
            }
        };
        // Parameters absent from this variant are unconstrained, not Unknown.
        let mut ret = ty.clone();
        if let Data(_, slots) = &mut ret {
            for (param, slot) in params.iter().zip(slots) {
                if !payload.iter().any(|t| t.mentions(param)) {
                    *slot = None;
                }
            }
        }
        let constructor = Function {
            mutates: Default::default(),
            def: Location {
                file: path.into(),
                span: span.clone(),
            },
            parameters: vec![],
            variadic: false,
            minimum: payload.len(),
            annotated: true,
            explicit_effects: true,
            sig: Sig {
                requires: vec![],
                vars: params.clone(),
                args: payload,
                ret,
                effects: Some(Default::default()),
            },
        };
        let id = qualify(pkg, tag);
        if idx.insert(id.clone(), constructor.clone()).is_some() {
            out.emit(
                span.clone(),
                "DuplicateDefinition",
                format!("duplicate constructor {tag}"),
            )
        }
        idx.insert(format!("#{}::{tag}", qualify(pkg, &name)), constructor);
    }
}

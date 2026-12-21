mod data;
mod declarations;
use crate::{
    Location, Report, extension, signature,
    syntax::Expr,
    types::{Definition, Names, Sig, Ty::*},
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
/// Perl's qw list carries the family and its ordered parameters as words.
fn header(key: Expr<'_>, names: &Names) -> Result<(String, Vec<String>), String> {
    if key.kind() == "quoted_word_list" {
        let mut words = key.get("content").split_whitespace();
        let name = words.next().ok_or("missing type name")?;
        let params = words.collect::<Vec<_>>();
        if !params
            .iter()
            .all(|v| v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
            || !extension::valid_name(name)
        {
            return Err("expected a type name and parameter names".into());
        }
        let head = if params.is_empty() {
            name.to_owned()
        } else {
            format!("{name}({})", params.join(","))
        };
        return signature::header(&head, names);
    }
    signature::header(
        extension::literal(key).ok_or("expected a literal type head")?,
        names,
    )
}

pub(crate) fn is_definition(n: Expr<'_>) -> bool {
    matches!(
        n.get("function"),
        "data" | "newtype" | "type" | "refine" | "prove"
    )
}
pub(crate) fn declarations(root: Expr<'_>) -> Vec<(&str, Expr<'_>)> {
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
    pub names: Names,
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
        if n.get("function") == "prove" {
            crate::obligation::claim(n, &names, out);
            continue;
        }
        if n.get("function") == "data" {
            data::collect(path, pkg, n, &mut names, idx, out);
            continue;
        }
        declarations::collect(path, pkg, n, &mut names, idx, out);
    }
    let projected = crate::rules::project(rules, path, root, &names, idx, out);
    for (pkg, n) in items {
        let Some(name) = n.field("name") else {
            continue;
        };
        let ps = params(n);
        let mut minimum = ps
            .iter()
            .filter(|p| p.kind() == "mandatory_parameter")
            .count();
        let ann = n.annotation(out);
        let sig = match ann.map(|a| signature::signature(a.get("value"), &names)) {
            Some(Ok(sig)) => {
                if n.field("body").is_none() && n.child("signature").is_none() {
                    minimum = sig.args.len();
                } else if ps.len() != sig.args.len() {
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
                requires: vec![],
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

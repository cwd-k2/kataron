//! Project literal Moo and Mouse declarations into ordinary method signatures.
use crate::{
    Location, Report,
    extension::literal,
    index::{Function, Index},
    signature,
    syntax::Expr,
    types::{Bindings, Fields, Sig, Ty, Ty::*},
};
use std::collections::BTreeMap;

pub(crate) fn framework(n: Expr<'_>) -> bool {
    n.kind() == "use_statement" && matches!(n.get("module"), "Moo" | "Mouse")
}
fn attribute<'a>(
    n: Expr<'a>,
    module: &str,
    names: &Bindings,
) -> Result<(Expr<'a>, &'a str, Ty, bool, bool), String> {
    let args = n.field("arguments").map(Expr::list).unwrap_or_default();
    let (key, opts) = args.split_first().ok_or("missing attribute")?;
    let name = literal(*key).ok_or("dynamic attribute name")?;
    let options = opts.iter().flat_map(|n| n.list()).collect::<Vec<_>>();
    let mut config = BTreeMap::new();
    if options.len() % 2 != 0 {
        return Err("dynamic attribute options".into());
    }
    for pair in options.chunks_exact(2) {
        let k = literal(pair[0]).ok_or("dynamic option")?;
        if !matches!(k, "is" | "isa" | "required") || config.insert(k, pair[1]).is_some() {
            return Err(format!("cannot infer option {k} for {name}"));
        }
    }
    let rw = match config.get("is").copied().and_then(literal) {
        Some("rw") => true,
        Some("ro") => false,
        _ => return Err("expected ro or rw".into()),
    };
    let required = match config.get("required").map(|n| n.text()) {
        None | Some("0") => false,
        Some("1") => true,
        _ => return Err("dynamic required flag".into()),
    };
    let isa = *config.get("isa").ok_or("no type constraint")?;
    let adapter = if module == "Moo" {
        "moo_isa"
    } else {
        "mouse_isa"
    };
    let raw = if isa.get("function") == adapter {
        isa.field("arguments")
            .and_then(literal)
            .ok_or("expected a literal adapter type")?
    } else if module == "Mouse" && matches!(literal(isa), Some("Int" | "Num" | "Str")) {
        literal(isa).unwrap()
    } else {
        return Err(format!("opaque {module} constraint for {name}"));
    };
    let ty = signature::value(raw, names)?;
    if ty == Void {
        return Err("Void attribute".into());
    }
    Ok((*key, name, ty, rw, required))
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
pub(crate) fn collect(
    path: &str,
    root: Expr<'_>,
    names: &Bindings,
    idx: &mut Index,
    out: &mut Report,
) {
    let (mut pkg, mut framework_name) = ("main", None);
    let mut classes = BTreeMap::<&str, (Location, Fields)>::new();
    for n in root.children() {
        if n.kind() == "package_statement" {
            pkg = n.get("name");
            framework_name = None;
        } else if framework(n) {
            framework_name = Some(n.get("module"));
        } else if let Some(module) = framework_name {
            let Some(has) = n.first().filter(|x| x.get("function") == "has") else {
                continue;
            };
            let (key, name, t, rw, required) = match attribute(has, module, names) {
                Ok(a) => a,
                Err(e) => {
                    out.emit(has.span(), "Unchecked", e);
                    continue;
                }
            };
            let def = Location {
                file: path.into(),
                span: key.span(),
            };
            let (_, fields) = classes
                .entry(pkg)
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
                )
            }
        }
    }
    for (pkg, (def, fields)) in classes {
        // Keep named argument metadata distinct from an explicit Perl sub new.
        idx.insert(
            format!("#new:{pkg}"),
            method(def, vec![Record(fields)], Named(pkg.into())),
        );
    }
}

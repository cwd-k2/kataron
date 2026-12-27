//! Static dictionary values reuse the ordinary checker. Proof lambdas
//! are restricted to lexical variables, abstraction and application.
use super::*;
use crate::types::Sig;

pub(crate) fn value(
    raw: &str,
    expected: &Ty,
    names: &Names,
    vars: &[String],
) -> Result<(), String> {
    let doc = crate::Document::new(format!("{raw};"));
    let root = doc.root();
    let mut out = Report::default();
    root.report_errors(|span, message| out.emit(span, "Syntax", message));
    if !out.issues.is_empty() || root.children().len() != 1 {
        return Err("expected one expression".into());
    }
    let n = root
        .first()
        .and_then(Expr::first)
        .ok_or("missing expression")?;
    let compiled = Default::default();
    let statements = root.module_items();
    let program = Program::lower(&index::declarations(root, &statements), "", &compiled);
    let definitions = Index::new();
    let annotations =
        index::Annotations::collect("", root, &statements, |_| Some(names), vars, &mut out);
    let mut c = Check {
        field_sites: Default::default(),
        layouts: &Default::default(),
        catalog: kataron_models::catalog::Catalog::bundled(),
        annotations: &annotations,
        constants: Default::default(),
        path: "",
        program: &program,
        pkg: "main".into(),
        hierarchy: &Default::default(),
        idx: index::lookup::Lookup::new(&definitions),
        names,
        rules: &Default::default(),
        imports: Default::default(),
        env: Env::new(),
        body: Body::default(),
        out: &mut out,
        depth: 0,
        unary_sites: Default::default(),
        array_items: Default::default(),
        given: vec![],
    };
    let t = c.expr(n);
    c.check_arg(n, expected, &t, "dictionary");
    if let Some(d) = out.issues.first() {
        return Err(d.message.clone());
    }
    if !out.pending.is_empty() {
        return Err("unresolved dictionary obligations".into());
    }
    Ok(())
}

pub(crate) fn proof(raw: &str, ty: &Ty) -> Result<(), String> {
    let doc = crate::Document::new(format!("{raw};"));
    let root = doc.root();
    let mut report = Report::default();
    root.report_errors(|span, message| report.emit(span, "Syntax", message));
    if !report.issues.is_empty() || root.children().len() != 1 || doc.extended() {
        return Err("invalid proof body".into());
    }
    let n = root.first().ok_or("missing proof")?;
    infer(n, Some(ty), &BTreeMap::new(), 0).map(|_| ())
}
fn infer(
    n: Expr<'_>,
    expected: Option<&Ty>,
    bindings: &BTreeMap<String, Ty>,
    depth: u8,
) -> Result<Ty, String> {
    if depth >= 48 {
        return Err("proof nesting limit".into());
    }
    let actual = match n.kind() {
        "expression_statement" | "block" | "parenthesized_expression"
            if n.children().len() == 1 =>
        {
            return infer(n.first().unwrap(), expected, bindings, depth + 1);
        }
        "scalar" => bindings
            .get(n.text())
            .cloned()
            .ok_or("unbound proof variable")?,
        "anonymous_subroutine_expression" => {
            let Some(Fn(sig)) = expected else {
                return Err("expected implication".into());
            };
            let params = index::params(n);
            if params.len() != sig.args.len() || n.field("attributes").is_some() {
                return Err("invalid proof parameters".into());
            }
            let mut inner = bindings.clone();
            let mut local = BTreeSet::new();
            for (p, ty) in params.iter().zip(&sig.args) {
                if p.kind() != "mandatory_parameter" {
                    return Err("expected a mandatory proof parameter".into());
                }
                let var = p.child("scalar").ok_or("missing proof parameter")?;
                if !local.insert(var.text()) {
                    return Err("duplicate proof parameter".into());
                }
                inner.insert(var.text().into(), ty.clone());
            }
            let body = n.field("body").ok_or("missing proof body")?;
            infer(body, Some(&sig.ret), &inner, depth + 1)?;
            Fn(sig.clone())
        }
        "coderef_call_expression" => {
            let f = n.first().ok_or("missing proof function")?;
            let Fn(sig) = infer(f, None, bindings, depth + 1)? else {
                return Err("proof is not a function".into());
            };
            let Sig { args, ret, .. } = *sig;
            let inputs = n.field("arguments").map_or_else(Vec::new, Expr::list);
            if inputs.len() != args.len() {
                return Err("proof argument count".into());
            }
            for (arg, want) in inputs.into_iter().zip(&args) {
                infer(arg, Some(want), bindings, depth + 1)?;
            }
            ret
        }
        _ => return Err(format!("{} is outside the proof language", n.kind())),
    };
    if expected.is_some_and(|t| *t != actual) {
        return Err("proof type mismatch".into());
    }
    Ok(actual)
}

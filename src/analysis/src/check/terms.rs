//! Static dictionary values reuse the ordinary checker for Perl callbacks.
use super::*;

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

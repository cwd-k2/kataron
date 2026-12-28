//! Opt-in lowering of inline annotations. Source spans are the only edit
//! coordinates. Never execute a phase block during collection or analysis.
use crate::{edits::Edits, schema::quote};
use kataron::{
    Report, Workspace, source, syntax::Expr, types::Names, workspace::Annotations,
    workspace::Checked,
};
use std::collections::BTreeMap;
mod assignment;
mod bundle;
mod fields;
mod native;
mod returns;
mod subroutine;
mod terms;

pub fn emit_checked_perl(ws: &Workspace, path: &str, strict: bool) -> Result<String, String> {
    compile(ws, path, strict, false, false)
}
pub fn emit_native_perl(
    ws: &Workspace,
    path: &str,
    strict: bool,
    runtime_only: bool,
) -> Result<String, String> {
    compile(ws, path, strict, true, runtime_only)
}

fn compile(
    ws: &Workspace,
    path: &str,
    strict: bool,
    native: bool,
    runtime_only: bool,
) -> Result<String, String> {
    if source::is_interface(path) {
        return Err("a .pt interface cannot be emitted or run".into());
    }
    if !ws.docs.contains_key(path) {
        return Err("missing input".into());
    }
    ws.analyze_with(|checked| {
        let output = Output {
            checked,
            elide: true,
        };
        output.validate_emission(strict, runtime_only)?;
        output.bundle(path, native, runtime_only)
    })
    .1
}

pub(super) struct Output<'a> {
    pub(super) elide: bool,
    pub(super) checked: &'a Checked<'a>,
}
impl Output<'_> {
    pub(crate) fn validate_emission(&self, strict: bool, runtime_only: bool) -> Result<(), String> {
        for (file, r) in self.checked.reports {
            if let Some(d) = r.issues().iter().find(|d| {
                strict
                    || if runtime_only {
                        matches!(
                            d.code,
                            "InvalidSignature" | "InvalidType" | "Syntax" | "DuplicateDefinition"
                        )
                    } else {
                        d.code != "Unchecked"
                    }
            }) {
                return Err(format!(
                    "{file}:{} [{}] {}",
                    self.checked.source_position(file, d.span.start).0 + 1,
                    d.code,
                    d.message
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn perl_body(
        &self,
        path: &str,
        native: bool,
        module: usize,
        start: usize,
    ) -> Result<String, String> {
        let doc = self.checked.docs.get(path).ok_or("missing input")?;
        if !doc.text.is_char_boundary(start) {
            return Err("invalid source offset".into());
        }
        let root = doc.root();
        let mut edits = Edits::default();
        if let Some(c) = root.contracts() {
            edits.erase.extend(c.erasures.clone());
        }
        self.field_checks(root, path, native, start, &mut edits)?;
        let mut pkg = "main";
        let mut dictionaries = BTreeMap::new();
        let mut callees = BTreeMap::new();
        for node in root.children() {
            if node.kind() == "package_statement" && node.child("block").is_none() {
                pkg = node.get("name");
                if node.span().end <= start {
                    continue;
                }
                if native && node.field("body").is_none() {
                    edits.at(node.span().end, " use Kataron::Runtime; ".into());
                }
            }
            if source::static_import(node) {
                edits.erase.push(node.span());
                continue;
            }
            let package_names = self
                .checked
                .names(path, pkg)
                .ok_or_else(|| format!("missing scope for {pkg} in {path}"))?;
            if node.kind() == "use_statement" {
                let module = node.get("module");
                let args = source::import_arguments(node);
                if self.checked.standalone_import(node, args.as_ref()) {
                    edits.erase.push(node.span());
                    continue;
                }
                if let Some(source::ImportArguments {
                    names,
                    replaceable: Some(span),
                }) = args
                {
                    let values = names
                        .iter()
                        .filter_map(|(name, _)| {
                            let qualified = source::qualify(module, name);
                            (!package_names.contains_key(&qualified)
                                || self.checked.has_function(&qualified))
                            .then(|| quote(name))
                        })
                        .collect::<Vec<_>>();
                    if names.len() != values.len() {
                        edits.replace(span, format!("({})", values.join(", ")));
                    }
                }
            }
            let mut emitter = Emitter {
                elide: self.elide,
                native,
                statement: node.span().start,
                module,
                edits: &mut edits,
                checked: self.checked,
                report: &self.checked.reports[path],
                annotations: self.checked.annotations(path),
                names: package_names,
                pkg,
                dictionaries: &mut dictionaries,
                callees: &mut callees,
            };
            emitter.walk(node, 0, "+{}")?;
        }
        let mut body = edits.apply(&doc.text)?;
        body.drain(..start);
        Ok(body)
    }
}
struct Emitter<'a> {
    elide: bool,
    native: bool,
    statement: usize,
    module: usize,
    edits: &'a mut Edits,
    checked: &'a Checked<'a>,
    report: &'a Report,
    annotations: &'a Annotations,
    names: &'a Names,
    pkg: &'a str,
    callees: &'a mut BTreeMap<String, (String, kataron::types::Ty)>,
    dictionaries: &'a mut BTreeMap<(String, String), String>,
}
fn boundary(native: bool) -> &'static str {
    if native {
        "Kataron::Runtime::Boundary"
    } else {
        "Kataron::Boundary"
    }
}
impl Emitter<'_> {
    fn boundary(&self) -> &'static str {
        boundary(self.native)
    }

    fn walk(&mut self, n: Expr<'_>, depth: u16, inherited: &str) -> Result<(), String> {
        if depth > 180 {
            return Err("executable nesting limit".into());
        }
        let start = n.span().start;
        if let Some((span, text, header)) = n.contracts().and_then(|c| c.terms.get(&start))
            && n.kind() == "expression_statement"
        {
            if header.body.is_some() {
                return Ok(());
            }
            let code = self.term(text, span.start)?;
            self.edits.at(start, code);
            return Ok(());
        }
        // Perl accepts a forward declaration without a signature. Retain
        // the static signature in the index and emit only the Perl name.
        if n.header().is_some()
            && n.field("body").is_none()
            && let Some(name) = n.field("name")
        {
            self.edits
                .replace(n.span(), format!("sub {};", name.text()));
            return Ok(());
        }

        let local;
        let env = if let (Some(header), Some(body)) = (n.header(), n.field("body")) {
            local = self.bind_sub(n, body, header.result.is_some())?;
            &local
        } else {
            inherited
        };
        self.guard_write(n, env)?;
        if self.rewrite_call(n)? {
            return Ok(());
        }
        for child in n.children() {
            self.walk(child, depth + 1, env)?
        }
        Ok(())
    }
}

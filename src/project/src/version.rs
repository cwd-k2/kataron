//! Extract the installed distribution version from inert source.
pub(super) use kataron::syntax::PerlVersion as Version;
use kataron::{
    Document,
    source::{import_arguments, quoted_literal, versions},
    syntax::Expr,
};
use std::{
    fs,
    io::{self, Read},
    path::Path,
};

// Resolve only the two short names exported by version. Package symbols
// can be declared later in the file, so check the entire module for
// competing definitions. Do this extra walk only for a short call.
fn imported_constructor(doc: &Document, package: &str, call: Expr<'_>) -> bool {
    let name = call.get("function");
    let Some(default) = versions().default_export(name) else {
        return false;
    };
    let qualified = format!("{package}::{name}");
    let mut imported = false;
    for (pkg, item) in doc.root().module_items() {
        if item.kind() == "subroutine_declaration_statement"
            && (item.get("name") == qualified || pkg == package && item.get("name") == name)
        {
            return false;
        }
        if pkg != package || item.kind() != "use_statement" {
            continue;
        }
        let version = item.get("module") == versions().package;
        let requested = match import_arguments(item) {
            None => version && default,
            Some(args) => {
                let selected = args.names.iter().any(|(word, _)| *word == name);
                if args.replaceable.is_none() && (selected || version) {
                    return false;
                }
                selected
            }
        };
        if requested {
            if !version || item.span().start >= call.span().start {
                return false;
            }
            imported = true;
        }
    }
    imported
}

// A decimal string and a dotted string can denote different versions.
// Only the standard single-string constructors have a known interpretation.
// Numeric constructor arguments may lose trailing zeros before dispatch.
fn expression(doc: &Document, pkg: &str, n: Expr<'_>) -> Option<String> {
    let dotted = match n.kind() {
        "version" | "number" => return Some(n.text().to_owned()),
        "method_call_expression" if n.get("invocant") == versions().package => {
            versions().dotted(n.get("method"))?
        }
        "function_call_expression" => {
            let function = n.get("function");
            let name = match function.rsplit_once("::") {
                Some((pkg, name))
                    if pkg == versions().package && versions().default_export(name).is_some() =>
                {
                    name
                }
                None if imported_constructor(doc, pkg, n) => function,
                _ => return None,
            };
            versions().dotted(name)?
        }
        _ => return quoted_literal(n).map(String::from),
    };
    let args = n.field("arguments")?.list();
    let [arg] = args.as_slice() else { return None };
    let raw = quoted_literal(*arg)?;
    if !dotted || raw.starts_with('v') {
        return Some(raw.to_owned());
    }
    // Dotted constructors supply a missing leading zero before the
    // version marker. The plain decimal parser groups digits differently.
    if raw == "." {
        return None;
    }
    let prefix = if raw.starts_with('.') { "v0" } else { "v" };
    Some(format!("{prefix}{raw}"))
}

struct Reader<'a> {
    doc: &'a Document,
    module: &'a str,
    qualified: String,
    value: Option<String>,
}

impl Reader<'_> {
    fn record(&mut self, value: String) -> Option<()> {
        self.value.replace(value).is_none().then_some(())
    }

    fn targets_version(&self, pkg: &str, lhs: Expr<'_>) -> bool {
        let mut pending = vec![lhs];
        while let Some(n) = pending.pop() {
            match n.kind() {
                "scalar"
                    if n.text() == self.qualified
                        || pkg == self.module && n.text() == "$VERSION" =>
                {
                    return true;
                }
                "variable_declaration" | "parenthesized_expression" | "list_expression" => {
                    pending.extend(n.children())
                }
                _ => (),
            }
        }
        false
    }

    fn scan(&mut self, pkg: &str, stmt: Expr<'_>) -> Option<()> {
        if stmt.kind() == "package_statement" {
            if pkg == self.module
                && let Some(v) = stmt.child("version")
            {
                self.record(v.text().to_owned())?;
            }
            // module_items visits package contents separately.
            return Some(());
        }
        if !stmt.text().contains("VERSION") {
            return Some(());
        }
        let direct = stmt
            .first()
            .filter(|_| stmt.kind() == "expression_statement")
            .map(Expr::id);
        let mut pending = vec![stmt];
        while let Some(n) = pending.pop() {
            let target = match n.kind() {
                "assignment_expression" => n.field("left"),
                "preinc_expression" | "postinc_expression" => n.field("operand"),
                "undef_expression" => n.first(),
                _ => None,
            };
            if n.kind() == "variable_declaration"
                && !n.text().starts_with("our")
                && self.targets_version(pkg, n)
            {
                return None;
            }
            if let Some(lhs) = target.filter(|lhs| self.targets_version(pkg, *lhs)) {
                let single = lhs.kind() == "scalar"
                    || lhs.kind() == "variable_declaration" && lhs.field("variable").is_some();
                if Some(n.id()) != direct || n.get("operator") != "=" || !single {
                    return None;
                }
                self.record(expression(self.doc, pkg, n.field("right")?)?)?;
            }
            pending.extend(n.children());
        }
        Some(())
    }
}

fn extract(doc: &Document, module: &str) -> Option<String> {
    let mut reader = Reader {
        doc,
        module,
        qualified: format!("${module}::VERSION"),
        value: None,
    };
    for (pkg, stmt) in doc.root().module_items() {
        if stmt.kind() == "block_statement"
            && let [item] = stmt.children().as_slice()
            && item.kind() == "expression_statement"
        {
            // Distribution tooling often scopes a qualified assignment
            // in a bare block. Earlier transfers would make it conditional.
            reader.scan(pkg, *item)?;
        } else if stmt.kind() == "phaser_statement"
            && stmt.text().starts_with("BEGIN")
            && stmt.text().contains("VERSION")
        {
            for item in stmt.child("block")?.children() {
                if item.kind() == "package_statement" {
                    return None;
                }
                reader.scan(pkg, item)?;
            }
        } else {
            reader.scan(pkg, stmt)?;
        }
    }
    reader.value
}

pub(super) fn installed(
    path: &Path,
    overlay: Option<&Document>,
    module: &str,
) -> io::Result<(String, Version)> {
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}: no unique literal version for {module}", path.display()),
        )
    };
    let owned;
    let doc = if let Some(doc) = overlay {
        doc
    } else {
        const LIMIT: u64 = 4 * 1024 * 1024;
        if !path.is_file() {
            return Err(invalid());
        }
        let mut data = Vec::new();
        fs::File::open(path)?
            .take(LIMIT + 1)
            .read_to_end(&mut data)?;
        if data.len() as u64 > LIMIT {
            return Err(invalid());
        }
        owned = Document::from_bytes(data)?;
        &owned
    };
    let raw = extract(doc, module).ok_or_else(invalid)?;
    let version = Version::parse(&raw).ok_or_else(invalid)?;
    Ok((raw, version))
}

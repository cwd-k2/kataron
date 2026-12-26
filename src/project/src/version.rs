//! Extract the installed distribution version from inert source.
pub(super) use kataron::syntax::PerlVersion as Version;
use kataron::{Document, source::literal};
use std::{
    fs,
    io::{self, Read},
    path::Path,
};

fn extract(doc: &Document, module: &str) -> Option<String> {
    let mut value = None;
    let qualified = format!("${module}::VERSION");
    for (pkg, stmt) in doc.root().module_items() {
        let raw = match stmt.kind() {
            "package_statement" if pkg == module => stmt.child("version").map(|n| n.text()),
            "expression_statement" => {
                let Some(assign) = stmt.first().filter(|n| n.kind() == "assignment_expression")
                else {
                    continue;
                };
                let left = assign.field("left")?;
                let name = left.child("scalar").unwrap_or(left).text();
                if !(name == qualified || pkg == module && name == "$VERSION") {
                    continue;
                }
                if assign.get("operator") != "=" || left.text().starts_with("my ") {
                    return None;
                }
                let rhs = assign.field("right")?;
                Some(match rhs.kind() {
                    "number" | "version" => rhs.text(),
                    _ => literal(rhs)?,
                })
            }
            _ => None,
        };
        if let Some(raw) = raw
            && value.replace(raw).is_some()
        {
            return None;
        }
    }
    value.map(String::from)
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

//! Compare the numeric components of literal Perl versions. Decimal fractions
//! contribute groups of three digits, dotted forms contribute integer parts.
use kataron::{Document, source::literal};
use std::{
    fs,
    io::{self, Read},
    path::Path,
};

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Version(Vec<u32>);
impl Version {
    pub fn parse(raw: &str) -> Option<Self> {
        if raw.len() > 256 || raw == "." {
            return None;
        }
        // Perl version accepts a missing zero in .01 or 1. but
        // rejects a missing final component in a dotted triple.
        let normalized;
        let raw = if raw.starts_with('.') {
            normalized = format!("0{raw}");
            &normalized
        } else if raw.ends_with('.') && raw.matches('.').count() == 1 && raw != "v." {
            normalized = format!("{raw}0");
            &normalized
        } else {
            raw
        };
        let value = raw.strip_prefix('v').unwrap_or(raw);
        if value.is_empty()
            || value.matches('_').count() > 1
            || value
                .split(['.', '_'])
                .any(|s| s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()))
            || value
                .split_once('_')
                .is_some_and(|(a, b)| !a.contains('.') || b.contains('.'))
        {
            return None;
        }
        let dotted = raw.starts_with('v') || value.matches('.').count() > 1;
        let value = value.replace('_', "");
        let mut parts = value.split('.');
        let mut numbers = vec![parts.next()?.parse().ok()?];
        if dotted {
            for part in parts {
                numbers.push(part.parse().ok()?);
            }
        } else if let Some(frac) = parts.next() {
            for group in frac.as_bytes().chunks(3) {
                let mut n = 0;
                for i in 0..3 {
                    n = n * 10 + u32::from(group.get(i).copied().unwrap_or(b'0') - b'0');
                }
                numbers.push(n);
            }
        }
        while numbers.last() == Some(&0) {
            numbers.pop();
        }
        Some(Self(numbers))
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decimal_and_dotted_versions() {
        for (a, b) in [
            ("1.20", "v1.200.0"),
            ("1.002_003", "1.2.3"),
            ("1.23_01", "v1.230.100"),
            ("v1.2.3_4", "1.002034"),
            ("0", "v0.0.0"),
            (".01", "v0.10.0"),
            ("1.", "v1.0.0"),
        ] {
            assert_eq!(Version::parse(a).unwrap(), Version::parse(b).unwrap());
        }
        assert!(Version::parse("1.2") > Version::parse("v1.2.0"));
        for invalid in [
            ".", "..", "1.2.", "v.", "v.2", "1..2", "_1", "1.2_3_4", "1_0", "v", "1e2", "1.2_3.4",
        ] {
            assert!(Version::parse(invalid).is_none());
        }
    }
}

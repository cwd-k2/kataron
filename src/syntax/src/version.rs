//! Compare the numeric components of literal Perl versions. Decimal fractions
//! contribute groups of three digits, dotted forms contribute integer parts.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(Vec<u32>);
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

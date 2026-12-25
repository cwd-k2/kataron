//! Offer an edit only for an unambiguous, single spelling error. Never
//! use the suggested field as evidence in a type judgment.
use crate::{Diagnostic, Report, Span, syntax::Expr, types::Fields};

fn identifier(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn one_edit(a: &[u8], b: &[u8]) -> bool {
    let (a, b) = if a.len() < b.len() { (b, a) } else { (a, b) };
    let n = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[n..], &b[n..]);
    match (a, b) {
        ([_, rest @ ..], _) if rest == b => true,
        ([_, x @ ..], [_, y @ ..]) if x == y => true,
        ([x, y, r @ ..], [u, v, s @ ..]) => x == v && y == u && r == s,
        _ => false,
    }
}

impl Report {
    pub(super) fn unknown_field(&mut self, span: Span, site: Expr<'_>, key: &str, fields: &Fields) {
        let mut issue = Diagnostic {
            span,
            code: "UnknownField",
            message: format!("unknown field {key}"),
            fix: None,
        };
        let raw = site.text();
        let quoted = raw.len() == key.len() + 2
            && raw.starts_with(['\'', '"'])
            && raw.ends_with(raw.as_bytes()[0] as char);
        if key.len() >= 3
            && identifier(key)
            && (raw == key || quoted && &raw[1..raw.len() - 1] == key)
        {
            let mut candidates = fields
                .keys()
                .filter(|name| identifier(name) && one_edit(key.as_bytes(), name.as_bytes()));
            if let (Some(name), None) = (candidates.next(), candidates.next()) {
                let start = site.span().start + usize::from(quoted);
                issue.fix = Some(crate::Fix {
                    title: format!("Replace {key} with {name}"),
                    span: start..start + key.len(),
                    replacement: name.clone(),
                });
            }
        }
        self.issues.push(issue)
    }
}

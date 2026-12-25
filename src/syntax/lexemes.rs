//! Walk only annotation spans confirmed by the shared contract scanner.
//! Both type navigation and highlighting skip names in comments and quotes.
use super::{Document, Span};

#[derive(Clone, Copy)]
pub(super) enum Part {
    Name,
    Variable,
    Comment,
    Text,
    Number,
    Operator,
    Brace,
}

impl Document {
    pub(crate) fn contract_label(&self, end: usize) -> bool {
        let rest = self.text[end..].trim_start();
        let suffix = rest.strip_prefix('?').unwrap_or(rest).trim_start();
        suffix.starts_with(':') && !suffix.starts_with("::")
    }

    pub(crate) fn contract_names(&self) -> Vec<Span> {
        let mut names = vec![];
        self.contract_parts(|span, part| {
            if matches!(part, Part::Name) && self.text[span.clone()].starts_with(char::is_uppercase)
            {
                names.push(span);
            }
        });
        names.sort_by_key(|s| s.start);
        names.dedup();
        names
    }

    pub(super) fn contract_parts(&self, mut emit: impl FnMut(Span, Part)) {
        let Some(c) = self.root().contracts() else {
            return;
        };
        for region in &c.erasures {
            let bytes = &self.text.as_bytes()[..region.end];
            let mut i = region.start;
            while i < bytes.len() {
                let start = i;
                let b = bytes[i];
                i += 1;
                let part = match b {
                    b'\'' | b'"' => {
                        while i < bytes.len() {
                            let ch = bytes[i];
                            i += 1;
                            if ch == b {
                                break;
                            }
                            if ch == b'\\' && i < bytes.len() {
                                i += 1;
                            }
                        }
                        Part::Text
                    }
                    b'#' => {
                        while i < bytes.len() && bytes[i] != b'\n' {
                            i += 1;
                        }
                        Part::Comment
                    }
                    b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'$' | b'@' | b'%' => {
                        while i < bytes.len() {
                            if bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' {
                                i += 1;
                            } else if bytes[i..].starts_with(b"::") {
                                i += 2;
                            } else {
                                break;
                            }
                        }
                        if b"$@%".contains(&b) {
                            Part::Variable
                        } else {
                            Part::Name
                        }
                    }
                    b'0'..=b'9' => {
                        while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                            i += 1;
                        }
                        Part::Number
                    }
                    b'-' if bytes.get(i) == Some(&b'>') => {
                        i += 1;
                        Part::Operator
                    }
                    b'{' | b'}' => Part::Brace,
                    b'=' | b'|' | b'&' | b'+' | b'?' | b'<' | b'>' | b':' => Part::Operator,
                    _ => continue,
                };
                emit(start..i, part);
            }
        }
    }
}

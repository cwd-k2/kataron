//! Apply edits in original byte coordinates, preserving source line numbers.
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Edits {
    insert: BTreeMap<usize, Insertions>,
    pub(super) erase: Vec<kataron::Span>,
}
// Nested expressions can add compile-time setup after an enclosing
// declaration was visited. Code at a shared byte offset must run between
// the preceding expression's closers and the next expression's openers.
#[derive(Default)]
struct Insertions {
    close: Vec<String>,
    prelude: Vec<String>,
    body: Vec<String>,
}

impl Edits {
    pub(crate) fn before_statement(&mut self, i: usize, s: String) {
        self.insert.entry(i).or_default().prelude.push(s)
    }

    pub(super) fn at(&mut self, i: usize, s: String) {
        self.insert.entry(i).or_default().body.push(s)
    }
    pub(crate) fn wrap(&mut self, r: kataron::Span, before: String, after: &str) {
        self.at(r.start, before);
        self.insert
            .entry(r.end)
            .or_default()
            .close
            .push(after.to_owned());
    }
    pub(super) fn replace(&mut self, r: kataron::Span, text: String) {
        self.at(r.start, text);
        self.erase.push(r);
    }
    pub(super) fn apply(self, src: &str) -> String {
        let mut buf = src.as_bytes().to_vec();
        for r in self.erase {
            for b in &mut buf[r] {
                if !matches!(*b, b'\n' | b'\r') {
                    *b = b' '
                }
            }
        }
        let s = String::from_utf8(buf).expect("complete syntax spans");
        let mut result = String::new();
        let mut last = 0;
        for (pos, edits) in self.insert {
            result.push_str(&s[last..pos]);
            result.extend(edits.close.into_iter().rev());
            result.extend(edits.prelude);
            result.extend(edits.body);
            last = pos
        }
        result.push_str(&s[last..]);
        result
    }
}

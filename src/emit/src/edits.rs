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
    close: Vec<Insertion>,
    prelude: Vec<String>,
    body: Vec<Insertion>,
}

type Renderer = Box<dyn FnOnce(&str, usize) -> String>;

enum Insertion {
    Text(String),
    Mark,
    Render(Renderer),
}

impl Insertion {
    fn apply(
        self,
        out: &mut String,
        stack: &mut Vec<(usize, usize)>,
        line: usize,
    ) -> Result<(), String> {
        match self {
            Self::Text(text) => out.push_str(&text),
            Self::Mark => stack.push((out.len(), line)),
            Self::Render(render) => {
                let (start, line) = stack.pop().expect("balanced expression edits");
                // Nested context-sensitive calls may contain other guards.
                // Bound expansion before allocating another set of arms.
                if out.len() - start > 4 * 1024 * 1024 {
                    return Err("return expression exceeds the emission budget".into());
                }
                let replacement = render(&out[start..], line);
                out.truncate(start);
                out.push_str(&replacement);
            }
        }
        Ok(())
    }
}

impl Edits {
    /// Render an expression after its children, using its original source line.
    pub(crate) fn transform(
        &mut self,
        r: kataron::Span,
        render: impl FnOnce(&str, usize) -> String + 'static,
    ) {
        self.insert
            .entry(r.start)
            .or_default()
            .body
            .push(Insertion::Mark);
        self.insert
            .entry(r.end)
            .or_default()
            .close
            .push(Insertion::Render(Box::new(render)));
    }
    pub(crate) fn before_statement(&mut self, i: usize, s: String) {
        self.insert.entry(i).or_default().prelude.push(s)
    }

    pub(super) fn at(&mut self, i: usize, s: String) {
        self.insert
            .entry(i)
            .or_default()
            .body
            .push(Insertion::Text(s))
    }
    pub(crate) fn wrap(&mut self, r: kataron::Span, before: String, after: &str) {
        self.at(r.start, before);
        self.insert
            .entry(r.end)
            .or_default()
            .close
            .push(Insertion::Text(after.to_owned()));
    }
    pub(super) fn replace(&mut self, r: kataron::Span, text: String) {
        self.at(r.start, text);
        self.erase.push(r);
    }
    pub(super) fn apply(self, src: &str) -> Result<String, String> {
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
        let mut stack = Vec::new();
        let mut line = 1;
        for (pos, edits) in self.insert {
            result.push_str(&s[last..pos]);
            line += s[last..pos].bytes().filter(|b| *b == b'\n').count();
            for edit in edits.close.into_iter().rev() {
                edit.apply(&mut result, &mut stack, line)?;
            }
            result.extend(edits.prelude);
            for edit in edits.body {
                edit.apply(&mut result, &mut stack, line)?;
            }
            last = pos
        }
        result.push_str(&s[last..]);
        Ok(result)
    }
}

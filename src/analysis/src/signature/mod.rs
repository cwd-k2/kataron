pub(crate) mod contract;
use crate::types::{Effects, Fields, Judgment, Names, Sig, Ty, Ty::*};

// Split static lists at their own nesting level.
pub(crate) fn parts<'a>(s: &'a str, separators: &str) -> Vec<&'a str> {
    let mut parts = vec![];
    let mut stack = vec![];
    let mut start = 0;
    let mut quote = None;
    for (i, c) in s.char_indices() {
        if let Some(q) = quote {
            if c == q && !s[..i].ends_with('\\') {
                quote = None
            }
            continue;
        }
        if stack.is_empty() && separators.contains(c) {
            parts.push(s[start..i].trim());
            start = i + c.len_utf8();
            continue;
        }
        match c {
            '\'' | '"' => quote = Some(c),
            '<' if !stack.contains(&'}') => stack.push('>'),
            '(' => stack.push(')'),
            '{' => stack.push('}'),
            '[' => stack.push(']'),
            '>' if s[..i].ends_with('-') => {}
            _ if stack.last() == Some(&c) => {
                stack.pop();
            }
            _ => {}
        }
    }
    parts.push(s[start..].trim());
    parts
}
type Parse<T> = Result<T, String>;
struct Parser<'a> {
    s: &'a str,
    vars: Vec<String>,
    names: &'a Names,
    depth: u8,
    abstracting: bool,
    locals: Vec<(String, Ty)>,
    obligations: Vec<Judgment>,
}
pub fn value(s: &str, names: &Names) -> Parse<Ty> {
    contract::value(s, names, &[])
}
const ATOMS: &[(&str, Ty)] = &[
    ("Int", Int),
    ("Num", Num),
    ("Str", Str),
    ("Bool", Bool),
    ("Undef", Undef),
    ("Any", Any),
    ("Void", Void),
    ("Never", Never),
];
fn primitive(n: &str) -> Option<Ty> {
    ATOMS
        .iter()
        .find(|(name, _)| *name == n)
        .map(|(_, ty)| ty.clone())
}

/// Names available without a lexical declaration. Consumers choose where
/// to present them, while the parser owns the accepted vocabulary.
pub fn annotation_names() -> impl Iterator<Item = &'static str> {
    ATOMS
        .iter()
        .map(|(name, _)| *name)
        .chain([
            "Tuple",
            "TupleRef",
            "Array",
            "ArrayRef",
            "Hash",
            "HashRef",
            "ScalarRef",
            "Type",
            "Effect",
            "Pure",
            "AnyEffect",
            "Kind",
            "Row",
            "Prop",
            "Context",
        ])
        .chain(crate::prelude::NOMINALS.iter().copied())
}
impl<'a> Parser<'a> {
    fn new(s: &'a str, names: &'a Names) -> Self {
        Self {
            s,
            vars: vec![],
            names,
            depth: 0,
            abstracting: false,
            locals: vec![],
            obligations: vec![],
        }
    }
    fn eat(&mut self, t: &str) -> bool {
        if let Some(rem) = self.s.trim_start().strip_prefix(t) {
            self.s = rem;
            true
        } else {
            false
        }
    }
    fn need(&mut self, t: &str) -> Parse<()> {
        if self.eat(t) {
            Ok(())
        } else {
            Err(format!(
                "expected {t} near '{}'",
                self.s.chars().take(30).collect::<String>()
            ))
        }
    }
    fn end(&self) -> Parse<()> {
        if self.s.trim().is_empty() {
            Ok(())
        } else {
            Err(format!("unexpected '{}'", self.s))
        }
    }
    fn name(&mut self) -> Parse<String> {
        self.s = self.s.trim_start();
        let n = self
            .s
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .unwrap_or(self.s.len());
        if n == 0 || self.s.as_bytes()[0].is_ascii_digit() {
            return Err("expected a name".into());
        }
        let v = self.s[..n].to_owned();
        self.s = &self.s[n..];
        Ok(v)
    }
}

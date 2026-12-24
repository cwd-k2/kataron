//! Extract only annotation ranges. The Perl parser confirms every anchor
//! before we accept it, so quoted text, POD and heredocs cannot declare facts.
use crate::Span;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Default, Debug)]
pub(crate) struct Header {
    pub binders: Vec<String>,
    pub effects: Option<String>,
    pub result: Option<String>,
    pub premises: Vec<String>,
    pub args: Vec<Option<String>>,
}
#[derive(Clone, Default)]
pub(crate) struct Contracts {
    pub subs: BTreeMap<usize, Header>,
    pub variables: BTreeMap<usize, String>,
    pub terms: BTreeMap<usize, (Span, String, Header)>,
    pub regions: Vec<Span>,
    pub validations: BTreeMap<usize, String>,
    pub erasures: Vec<Span>,
}
#[derive(Clone)]
struct Edit {
    anchor: usize,
    kind: &'static str,
    erase: Vec<Span>,
    vars: Vec<(usize, String)>,
    header: Header,
    end: usize,
}
impl Edit {
    fn new(anchor: usize, kind: &'static str) -> Self {
        Self {
            anchor,
            kind,
            erase: vec![],
            vars: vec![],
            header: Header::default(),
            end: anchor,
        }
    }
}
struct Scan<'a> {
    src: &'a str,
    pos: usize,
}
impl<'a> Scan<'a> {
    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }
    fn skip(&mut self) {
        loop {
            let rest = self.rest().trim_start();
            self.pos = self.src.len() - rest.len();
            if !rest.starts_with('#') {
                break;
            }
            self.pos += rest.find('\n').unwrap_or(rest.len());
        }
    }
    fn take(&mut self, s: &str) -> bool {
        self.skip();
        if self.rest().starts_with(s) {
            self.pos += s.len();
            true
        } else {
            false
        }
    }
    fn ident(&mut self) -> &'a str {
        let s = self.rest();
        let n = s
            .bytes()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == b'_')
            .count();
        self.pos += n;
        &s[..n]
    }
    // Delimiters inside a refinement are Perl comparisons, not type arguments.
    fn until(&mut self, stops: &[u8], angles: bool) -> Option<&'a str> {
        let start = self.pos;
        let mut stack = vec![];
        while let Some(&c) = self.rest().as_bytes().first() {
            if stack.is_empty()
                && stops.contains(&c)
                && !(c == b'{' && self.src[..self.pos].trim_end().ends_with('+'))
            {
                break;
            }
            if c == b'#' {
                self.skip();
                continue;
            }
            if c == b';' && !stack.contains(&b'}') && stops != b"}" {
                break;
            }
            if self.rest().starts_with("->") {
                self.pos += 2;
                continue;
            }
            self.pos += 1;
            match c {
                b'\'' | b'"' => loop {
                    let b = *self.src.as_bytes().get(self.pos)?;
                    self.pos += 1;
                    if b == c {
                        break;
                    }
                    if b == b'\\' {
                        self.pos += 1;
                        if self.pos > self.src.len() {
                            return None;
                        }
                    }
                },
                b'(' => stack.push(b')'),
                b'[' => stack.push(b']'),
                b'{' => stack.push(b'}'),
                b'<' if angles
                    && !stack.contains(&b'}')
                    && !self.rest().starts_with('=')
                    && !(stops == b"{;"
                        && self.src[start..self.pos].contains("where")
                        && self.src[start..self.pos].contains('$')) =>
                {
                    stack.push(b'>')
                }
                _ if stack.last() == Some(&c) => {
                    stack.pop();
                }
                b')' | b']' | b'}' => return None,
                _ => {}
            }
            while !self.src.is_char_boundary(self.pos) {
                self.pos += 1
            }
        }
        stack.is_empty().then(|| self.src[start..self.pos].trim())
    }
    fn group(&mut self, open: &str, close: &str) -> Option<&'a str> {
        if !self.take(open) {
            return None;
        }
        let v = self.until(close.as_bytes(), true)?;
        self.take(close).then_some(v)
    }
    fn annotation(&mut self, e: &mut Edit, key: usize, stops: &[u8]) -> Option<Option<String>> {
        self.skip();
        let start = self.pos;
        if self.rest().starts_with("::") || self.rest().starts_with(":T(") || !self.take(":") {
            return Some(None);
        }
        let raw = self.until(stops, true)?;
        if raw.starts_with("T(") || matches!(raw, "shared" | "unique" | "lvalue" | "method") {
            return None;
        }
        let value = clean(raw);
        e.erase.push(start..self.pos);
        e.vars.push((key, value.clone()));
        Some(Some(value))
    }
    fn binding(&mut self, at: usize, sub: bool) -> Option<Edit> {
        let mut e = Edit::new(at, if sub { "sub" } else { "my" });
        self.skip();
        if sub {
            self.ident();
            while self.take("::") {
                self.ident();
            }
            let start = self.pos;
            if let Some(v) = self.group("<", ">") {
                e.header.binders.push(clean(v))
            }
            if let Some(v) = self.group("[", "]") {
                e.header.effects = Some(clean(v))
            }
            if self.pos > start && !self.src[start..self.pos].trim().is_empty() {
                e.erase.push(start..self.pos)
            }
        }
        if self.take("(") {
            while !self.take(")") {
                let key = self.pos;
                if self.take("$") || self.take("@") || self.take("%") {
                    self.ident();
                } else if !self.take("undef") {
                    return None;
                }
                let arg = self.annotation(&mut e, key, b"=,)")?;
                e.header.args.push(arg);
                if self.take("=") {
                    self.until(b",)", false)?;
                }
                if !self.take(",") {
                    if !self.take(")") {
                        return None;
                    }
                    break;
                }
            }
            if sub {
                self.skip();
                let start = self.pos;
                let result = self.take(":");
                if result || self.rest().starts_with("where") {
                    let tail = clean(self.until(b"{;", true)?);
                    let (ret, premise) = tail
                        .match_indices("where")
                        .find(|(at, _)| {
                            (*at == 0 || tail[..*at].ends_with(char::is_whitespace))
                                && tail[*at + 5..].starts_with(char::is_whitespace)
                        })
                        .map_or((tail.as_str(), None), |(at, _)| {
                            (&tail[..at], Some(&tail[at + 5..]))
                        });
                    if result {
                        e.header.result = Some(ret.trim().into())
                    }
                    if let Some(p) = premise {
                        e.header.premises.push(p.trim().into())
                    }
                    e.erase.push(start..self.pos);
                }
            } else {
                self.annotation(&mut e, at, b"=;}")?;
            }
        } else if !sub {
            let key = self.pos;
            if !(self.take("$") || self.take("@") || self.take("%")) {
                return None;
            }
            self.ident();
            self.annotation(&mut e, key, b"=;}")?;
        }
        e.end = self.pos;
        (!e.erase.is_empty()).then_some(e)
    }
    fn validation(&mut self, at: usize) -> Option<Edit> {
        let start = self.pos;
        let ty = self.group("<", ">")?;
        let mut e = Edit::new(at, "validate");
        e.header.result = Some(ty.into());
        e.erase.push(start..self.pos);
        e.end = self.pos;
        self.take("(").then_some(e)
    }
    fn term(&mut self, at: usize, word: &str) -> Option<Edit> {
        self.skip();
        let mut e = Edit::new(at, word_kind(word));
        if word == "where" {
            if let Some(v) = self.group("<", ">") {
                e.header.binders.push(clean(v))
            }
            e.header.premises.push(clean(self.group("(", ")")?));
            if !self.take("{") {
                return None;
            }
            e.erase.push(at..self.pos);
            e.end = self.pos;
            self.until(b"}", false)?;
            e.erase.push(self.pos..self.pos + 1);
            if !self.take("}") {
                return None;
            }
        } else {
            let raw = self.until(b";}", false)?;
            if !raw.contains('=') || raw.starts_with("=>") || raw.starts_with('(') {
                return None;
            }
            if word == "data"
                && raw
                    .split_once('=')
                    .is_some_and(|(head, _)| head.contains('(') && !head.contains('<'))
            {
                return None;
            }
            e.end = self.pos;
            e.erase.push(at..self.pos);
        }
        Some(e)
    }
}
fn clean(s: &str) -> String {
    let mut bytes = s.as_bytes().to_vec();
    let mut quote = None;
    let mut comment = false;
    let mut escaped = false;
    for b in &mut bytes {
        if comment {
            if *b == b'\n' {
                comment = false
            } else {
                *b = b' '
            }
        } else if let Some(q) = quote {
            if escaped {
                escaped = false
            } else if *b == b'\\' {
                escaped = true
            } else if *b == q {
                quote = None
            }
        } else if *b == b'#' {
            comment = true;
            *b = b' '
        } else if matches!(*b, b'\'' | b'"') {
            quote = Some(*b)
        }
    }
    String::from_utf8(bytes).unwrap()
}
fn word_kind(s: &str) -> &'static str {
    if s == "where" { "where" } else { "term" }
}
fn mask(src: &str, edits: &[Edit]) -> String {
    let mut buf = src.as_bytes().to_vec();
    for edit in edits {
        for r in &edit.erase {
            for b in &mut buf[r.clone()] {
                if *b != b'\n' {
                    *b = b' '
                }
            }
        }
        if edit.kind == "term" {
            buf[edit.anchor] = b'0'
        }
        if edit.kind == "where" {
            buf[edit.anchor] = b'0';
            buf[edit.anchor + 1] = b';'
        }
    }
    String::from_utf8(buf).expect("whole characters masked")
}
pub(super) fn lower(src: &str) -> Option<(String, Contracts)> {
    if !src.contains([':', '<', '[']) && !src.contains("data ") && !src.contains("impl ") {
        return None;
    }
    let mut edits = vec![];
    let mut scan = Scan { src, pos: 0 };
    while let Some(i) = scan.rest().find(|c: char| c.is_ascii_alphabetic()) {
        scan.pos += i;
        let at = scan.pos;
        let word = scan.ident();
        if at > 0 && src.as_bytes()[at - 1].is_ascii_alphanumeric() {
            continue;
        }
        if at > 0 && b"$@%&_:".contains(&src.as_bytes()[at - 1]) {
            continue;
        }
        let mut probe = Scan { ..scan };
        let edit = match word {
            "validate" | "resolve" => probe.validation(at),
            "sub" | "my" => probe.binding(at, word == "sub"),
            "def" | "impl" | "data" | "where"
                if src[..at]
                    .trim_end_matches([' ', '\t', '\r'])
                    .ends_with([';', '{', '}', '\n'])
                    || src[..at].trim().is_empty() =>
            {
                probe.term(at, word)
            }
            _ => None,
        };
        if let Some(edit) = edit {
            scan.pos = edit.end;
            edits.push(edit)
        }
    }
    if edits.is_empty() {
        return None;
    }
    let tree = super::parser().parse(mask(src, &edits), None)?;
    let mut valid = BTreeSet::new();
    let mut todo = vec![tree.root_node()];
    while let Some(n) = todo.pop() {
        let kind = match n.kind() {
            "function_call_expression" => "validate",
            "variable_declaration" => "my",
            "subroutine_declaration_statement" | "anonymous_subroutine_expression" => "sub",
            "expression_statement" => "term",
            _ => "",
        };
        if !kind.is_empty() {
            valid.insert((n.start_byte(), kind));
        }
        todo.extend(n.named_children(&mut n.walk()).filter(|c| !c.is_extra()));
    }
    edits.retain(|e| valid.contains(&(e.anchor, if e.kind == "where" { "term" } else { e.kind })));
    if edits.is_empty() {
        return None;
    }
    let text = mask(src, &edits);
    let mut table = Contracts::default();
    let mut scopes: Vec<(usize, Header)> = vec![];
    for e in edits {
        table.erasures.extend(e.erase.iter().cloned());
        scopes.retain(|(end, _)| *end > e.anchor);
        if e.kind == "where" {
            scopes.push((e.erase[1].start, e.header));
            continue;
        }
        let mut h = e.header;
        for (_, outer) in scopes.iter().rev() {
            h.binders.splice(0..0, outer.binders.clone());
            h.premises.splice(0..0, outer.premises.clone());
        }
        match e.kind {
            "validate" => {
                table.validations.insert(e.anchor, h.result.unwrap());
            }
            "term" => {
                let range = e.anchor..e.end;
                table
                    .terms
                    .insert(e.anchor, (range.clone(), clean(&src[range]), h));
            }
            "sub" => {
                table.subs.insert(e.anchor, h);
            }
            _ => {}
        }
        table.variables.extend(e.vars);
        table.regions.extend(e.erase);
    }
    Some((text, table))
}

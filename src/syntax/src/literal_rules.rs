//! Literal static terms shared by the bootstrap policy and project modules.
//! The syntax policy must be readable before a Perl parse can even start.
use std::collections::BTreeSet;

pub type Words<'a> = Vec<&'a str>;
pub struct Clause<'a> {
    pub name: &'a str,
    pub head: Words<'a>,
    pub body: Vec<Words<'a>>,
}

#[derive(Debug)]
pub enum Literal<'a> {
    Atom(&'a str),
    Parameter(&'a str),
    List(Vec<Self>),
}
pub struct Rule<'a> {
    pub label: &'a str,
    pub rows: Vec<Vec<Literal<'a>>>,
    pub goal: bool,
}

struct Reader<'a>(&'a str);
type Result<T> = std::result::Result<T, String>;
impl<'a> Reader<'a> {
    fn skip(&mut self) {
        self.0 = self.0.trim_start();
        while self.0.starts_with('#') {
            self.0 = self
                .0
                .split_once('\n')
                .map_or("", |(_, tail)| tail.trim_start());
        }
    }
    fn eat(&mut self, token: &str) -> bool {
        self.skip();
        if let Some(rest) = self.0.strip_prefix(token) {
            self.0 = rest;
            return true;
        }
        false
    }
    fn need(&mut self, token: &str) -> Result<()> {
        self.eat(token)
            .then_some(())
            .ok_or_else(|| format!("expected {token} in static rule"))
    }
    fn atom(&mut self) -> Result<&'a str> {
        self.need("'")?;
        let (s, rest) = self.0.split_once('\'').ok_or("unterminated rule atom")?;
        if s.contains('\\') {
            return Err("escaped atom in static rule".into());
        }
        self.0 = rest;
        Ok(s)
    }
    fn list(&mut self, depth: u8) -> Result<Vec<Literal<'a>>> {
        if depth > 24 {
            return Err("static rule nesting limit".into());
        }
        self.need("[")?;
        let mut items = vec![];
        while !self.eat("]") {
            items.push(if self.0.starts_with('[') {
                Literal::List(self.list(depth + 1)?)
            } else if self.eat("$") {
                let n = self
                    .0
                    .bytes()
                    .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                    .count();
                let (name, rest) = self.0.split_at(n);
                if !identifier(name) {
                    return Err("invalid static slot".into());
                }
                self.0 = rest;
                Literal::Parameter(name)
            } else {
                Literal::Atom(self.atom()?)
            });
            if self.eat("]") {
                break;
            }
            self.need(",")?;
        }
        Ok(items)
    }
    fn rule(&mut self, name: &'a str, goal: bool) -> Result<Rule<'a>> {
        self.need(if goal { "goal" } else { "rule" })?;
        self.need("(")?;
        self.skip();
        let label = if self.0.starts_with('\'') {
            let label = self.atom()?;
            self.need(",")?;
            label
        } else {
            name
        };
        let mut rows = vec![self.list(0)?];
        while self.eat(",") {
            rows.push(self.list(0)?)
        }
        self.need(")")?;
        if goal && rows.len() != 1 {
            return Err("expected one goal".into());
        }
        Ok(Rule { label, rows, goal })
    }
}

pub fn prefix(rhs: &str, goal: bool) -> Result<(Rule<'_>, &str)> {
    let mut reader = Reader(rhs);
    let rule = reader.rule("", goal)?;
    Ok((rule, reader.0))
}

pub fn collect(source: &str) -> Result<Vec<Clause<'_>>> {
    let mut reader = Reader(source);
    reader.need("package")?;
    let (pkg, rest) = reader.0.split_once(';').ok_or("missing package")?;
    if !pkg.trim().split("::").all(identifier) {
        return Err("invalid package".into());
    }
    reader.0 = rest;
    let mut seen = BTreeSet::new();
    let mut clauses = vec![];
    while reader.eat("def") {
        let (name, rest) = reader.0.split_once(':').ok_or("missing classification")?;
        let name = name.trim();
        if !identifier(name) || !seen.insert(name) {
            return Err(format!("invalid or duplicate rule {name}"));
        }
        reader.0 = rest;
        reader.need("Rule")?;
        reader.need("=")?;
        let rule = reader.rule(name, false)?;
        reader.need(";")?;
        let mut body = rule
            .rows
            .into_iter()
            .map(|row| {
                row.into_iter()
                    .map(|item| match item {
                        Literal::Atom(v) => Ok(v),
                        _ => Err("expected a flat operand list".to_string()),
                    })
                    .collect::<Result<Words>>()
            })
            .collect::<Result<Vec<_>>>()?;
        let head = body.remove(0);
        clauses.push(Clause { name, head, body });
    }
    if !reader.0.is_empty() {
        return Err("unexpected statement in static rules".into());
    }
    Ok(clauses)
}
fn identifier(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

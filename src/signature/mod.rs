pub(crate) mod contract;
mod function;
// Attribute bodies have their own grammar, independent of Perl tokenization.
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
    binding: bool,
    rows: std::collections::BTreeMap<String, Vec<String>>,
    names: &'a Names,
    depth: u8,
    obligations: Vec<Judgment>,
}
pub fn signature(s: &str, names: &Names) -> Parse<Sig> {
    let mut p = Parser::new(s, names);
    // A callback inside an input shares the outer signature's binders.
    p.binding = true;
    let mut sig = p.function(vec![])?;
    if !p.s.trim().is_empty() {
        if p.name()? != "where" {
            return Err("expected where after signature".into());
        }
        loop {
            let goal = p.judgment()?;
            if let Judgment::Subtype(a, _) = &goal {
                if !matches!(a, Var(_)) {
                    return Err("a where bound must start with a type parameter".into());
                }
            }
            if sig.requires.contains(&goal) {
                return Err(format!("duplicate requirement {goal}"));
            }
            sig.requires.push(goal);
            if !p.eat(",") {
                break;
            }
        }
    }
    p.end()?;
    p.vars.sort();
    sig.vars = p.vars;
    Ok(sig)
}
pub fn judgment(s: &str, names: &Names) -> Parse<Judgment> {
    let mut p = Parser::new(s, names);
    let goal = p.judgment()?;
    p.end()?;
    Ok(goal)
}
pub fn value(s: &str, names: &Names) -> Parse<Ty> {
    scoped_value(s, names, &[])
}
pub(crate) fn scoped_value(s: &str, names: &Names, vars: &[String]) -> Parse<Ty> {
    let mut p = Parser::new(s, names);
    p.vars = vars.to_vec();
    let t = p.ty()?;
    p.end()?;
    if t == Void {
        return Err("Void is only a return contract".into());
    }
    Ok(t)
}
fn primitive(n: &str) -> Option<Ty> {
    Some(match n {
        "Int" => Int,
        "Num" => Num,
        "Bool" => Bool,
        "Str" => Str,
        "Undef" => Undef,
        "Any" => Any,
        "Void" => Void,
        "Never" => Never,
        _ => return None,
    })
}
impl<'a> Parser<'a> {
    fn new(s: &'a str, names: &'a Names) -> Self {
        Self {
            s,
            vars: vec![],
            names,
            binding: false,
            rows: Default::default(),
            depth: 0,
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
    fn ty(&mut self) -> Parse<Ty> {
        if self.depth >= 48 {
            return Err("type nesting limit".into());
        }
        self.depth += 1;
        let mut t = self.primary()?;
        while self.eat("|") {
            let b = self.primary()?;
            if t == Void || b == Void {
                return Err("Void is not a value".into());
            }
            t = t.join(b)
        }
        self.depth -= 1;
        Ok(t)
    }
    fn value_type(&mut self) -> Parse<Ty> {
        let t = self.ty()?;
        if t == Void {
            return Err("Void is only a return contract".into());
        }
        Ok(t)
    }
    fn binder(&mut self, prefix: &str, n: &str) -> Parse<()> {
        let key = format!("{prefix}{n}");
        if !variable(n) {
            return Err(format!("expected a lowercase variable, got {n}"));
        }
        if !self.vars.contains(&key) {
            if !self.binding {
                return Err(format!("unbound variable {key}"));
            }
            self.vars.push(key);
        }
        Ok(())
    }
    fn brace(&mut self) -> Parse<Ty> {
        if self.eat("}") {
            return Ok(Record(Fields::new()));
        }
        // A colon after the first (possibly optional) key selects a record.
        // Otherwise this is a homogeneous map, including {Int?} and {{x: Int}}.
        let start = self.s;
        let record = self.name().is_ok() && {
            self.eat("?");
            self.eat(":")
        };
        self.s = start;
        if !record {
            let element = self.value_type()?;
            self.need("}")?;
            return Ok(Hash(Box::new(element)));
        }
        let mut fields = Fields::new();
        loop {
            let k = self.name()?;
            let optional = self.eat("?");
            self.need(":")?;
            let v = self.value_type()?;
            if fields.insert(k.clone(), (v, optional)).is_some() {
                return Err(format!("duplicate field {k}"));
            }
            if self.eat("}") {
                return Ok(Record(fields));
            }
            self.need(",")?;
            if self.eat("..") {
                let row = self.name()?;
                self.binder("..", &row)?;
                self.need("}")?;
                let keys = fields.keys().cloned().collect::<Vec<_>>();
                if self
                    .rows
                    .insert(row.clone(), keys.clone())
                    .is_some_and(|v| v != keys)
                {
                    return Err(format!("inconsistent field prefix for ..{row}"));
                }
                return Ok(Open(fields, row));
            }
        }
    }
    fn primary(&mut self) -> Parse<Ty> {
        let t = if self.eat("(") {
            // Parse the first term once. A lone term groups a union, an
            // arrow or comma starts a callback with the same leading term.
            let mut args = vec![];
            if !self.s.trim_start().starts_with("->") {
                args.push(self.value_type()?);
            }
            let t = if !args.is_empty() && self.s.trim_start().starts_with(')') {
                args.pop().unwrap()
            } else {
                Fn(Box::new(self.function(args)?))
            };
            self.need(")")?;
            t
        } else if self.eat("[") {
            let t = self.value_type()?;
            self.need("]")?;
            t.array()
        } else if self.eat("{") {
            self.brace()?
        } else {
            let n = self.name()?;
            if variable(&n) {
                if !self.vars.contains(&n) {
                    if !self.binding {
                        return Err(format!("unbound type variable {n}"));
                    }
                    self.vars.push(n.clone());
                }
                Var(n)
            } else if let Some(t) = primitive(&n) {
                t
            } else {
                let def = self
                    .names
                    .get(&n)
                    .ok_or_else(|| format!("unknown type {n}"))?;
                if def.params.is_empty() {
                    def.body.clone()
                } else {
                    self.need("(")?;
                    let mut args = vec![self.value_type()?];
                    while self.eat(",") {
                        args.push(self.value_type()?);
                    }
                    self.need(")")?;
                    if args.len() != def.params.len() {
                        return Err(format!(
                            "{n} expects {} type arguments, got {}",
                            def.params.len(),
                            args.len()
                        ));
                    }
                    let map = def.params.iter().cloned().zip(args).collect();
                    def.instantiate(&map)?
                }
            }
        };
        if self.eat("?") {
            if t == Void {
                return Err("Void is not a value".into());
            }
            Ok(t.nullable())
        } else {
            Ok(t)
        }
    }
}

/// Only a definition head can introduce parameters for a type body.
pub(crate) fn header(s: &str, names: &Names) -> Parse<(String, Vec<String>)> {
    let mut p = Parser::new(s, names);
    let name = p.name()?;
    if !crate::extension::valid_name(&name) || names.contains_key(&name) {
        return Err(format!("invalid or duplicate type {name}"));
    }
    let mut params = vec![];
    if p.eat("(") {
        loop {
            let v = p.name()?;
            if !variable(&v) || params.contains(&v) {
                return Err(format!("invalid type parameter {v}"));
            }
            params.push(v);
            if p.eat(")") {
                break;
            }
            p.need(",")?;
        }
    }
    p.end()?;
    Ok((name, params))
}
fn variable(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase()) && name != "where"
}

/// Instance parameters are introduced only by the conclusion.
pub(crate) fn instance(text: &str) -> Parse<Vec<(String, Vec<Ty>)>> {
    let names = Names::new();
    let mut p = Parser::new(text, &names);
    p.binding = true;
    let mut rows = vec![];
    loop {
        let name = p.name()?;
        if !name.as_bytes()[0].is_ascii_uppercase() {
            return Err("expected an uppercase predicate name".into());
        }
        p.need("(")?;
        let mut args = vec![p.argument()?];
        while p.eat(",") {
            args.push(p.argument()?);
        }
        p.need(")")?;
        rows.push((name, args));
        if rows.len() == 1 {
            p.binding = false;
            if !p.eat("where") {
                break;
            }
        } else if !p.eat(",") {
            break;
        }
    }
    p.end()?;
    Ok(rows)
}

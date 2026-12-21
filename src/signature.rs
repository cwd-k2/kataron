// Attribute bodies have their own grammar, independent of Perl tokenization.
use crate::types::{Bindings, Fields, Judgment, Sig, Ty, Ty::*};
use std::collections::BTreeSet;
type Parse<T> = Result<T, String>;
struct Parser<'a> {
    s: &'a str,
    vars: Vec<String>,
    names: &'a Bindings,
    depth: u8,
}
pub fn signature(s: &str, names: &Bindings) -> Parse<Sig> {
    let mut p = Parser::new(s, names);
    if p.eat("<") {
        loop {
            let name = p.name()?;
            if !name.starts_with(|c: char| c.is_ascii_uppercase())
                || p.vars.contains(&name)
                || p.names.contains_key(&name)
                || primitive(&name).is_some()
            {
                return Err(format!("invalid type parameter {name}"));
            }
            p.vars.push(name);
            if p.eat(">") {
                break;
            }
            p.need(",")?;
        }
    }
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
    sig.vars = p.vars;
    Ok(sig)
}
pub fn judgment(s: &str, names: &Bindings) -> Parse<Judgment> {
    let mut p = Parser::new(s, names);
    let goal = p.judgment()?;
    p.end()?;
    Ok(goal)
}
pub fn value(s: &str, names: &Bindings) -> Parse<Ty> {
    let mut p = Parser::new(s, names);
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
    fn new(s: &'a str, names: &'a Bindings) -> Self {
        Self {
            s,
            vars: vec![],
            names,
            depth: 0,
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
    fn judgment(&mut self) -> Parse<Judgment> {
        let start = self.s;
        if let Ok(name) = self.name() {
            if self.eat("(") {
                if !name.starts_with(|c: char| c.is_ascii_uppercase()) {
                    return Err("predicate names must start with an uppercase letter".into());
                }
                let mut args = vec![self.value_type()?];
                while self.eat(",") {
                    args.push(self.value_type()?);
                }
                self.need(")")?;
                return Ok(Judgment::Predicate(name, args));
            }
        }
        self.s = start;
        let left = self.value_type()?;
        self.need("<:")?;
        Ok(Judgment::Subtype(left, self.value_type()?))
    }
    fn function(&mut self, mut args: Vec<Ty>) -> Parse<Sig> {
        if !self.eat("->") {
            if !args.is_empty() {
                self.need(",")?;
            }
            loop {
                let t = self.ty()?;
                if t == Void {
                    return Err("Void is only a return contract".into());
                }
                args.push(t);
                if self.eat("->") {
                    break;
                }
                self.need(",")?
            }
        }
        let ret = self.ty()?;
        let mut effects = None;
        if self.eat("!") {
            self.need("[")?;
            let mut es = BTreeSet::new();
            if !self.eat("]") {
                loop {
                    es.insert(self.name()?);
                    if self.eat("]") {
                        break;
                    }
                    self.need(",")?
                }
            }
            effects = Some(es)
        }
        Ok(Sig {
            requires: vec![],
            vars: vec![],
            args,
            ret,
            effects,
        })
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
            if self.vars.contains(&n) {
                Var(n)
            } else {
                primitive(&n)
                    .or_else(|| self.names.get(&n).cloned())
                    .ok_or_else(|| format!("unknown type {n}"))?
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

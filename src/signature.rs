// Attribute bodies have their own grammar, independent of Perl tokenization.
use crate::types::{Bindings, Fields, Sig, Ty, Ty::*};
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
            if p.vars.contains(&name) || p.names.contains_key(&name) || primitive(&name).is_some() {
                return Err(format!("invalid type parameter {name}"));
            }
            p.vars.push(name);
            if p.eat(">") {
                break;
            }
            p.need(",")?;
        }
    }
    let sig = p.function()?;
    p.end()?;
    Ok(sig)
}
pub fn value(s: &str, names: &Bindings) -> Parse<Ty> {
    let mut p = Parser::new(s, names);
    let t = p.ty()?;
    p.end()?;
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
            .find(|c: char| !c.is_alphanumeric() && c != '_')
            .unwrap_or(self.s.len());
        if n == 0 || self.s.as_bytes()[0].is_ascii_digit() {
            return Err("expected a name".into());
        }
        let v = self.s[..n].to_owned();
        self.s = &self.s[n..];
        Ok(v)
    }
    fn function(&mut self) -> Parse<Sig> {
        let mut args = vec![];
        if !self.eat("->") {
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
            vars: self.vars.clone(),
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
    fn primary(&mut self) -> Parse<Ty> {
        let t = if self.eat("(") {
            let t = Fn(Box::new(self.function()?));
            self.need(")")?;
            t
        } else if self.eat("{") {
            let mut fields = Fields::new();
            if !self.eat("}") {
                loop {
                    let k = self.name()?;
                    let optional = self.eat("?");
                    self.need("=>")?;
                    let v = self.ty()?;
                    if v == Void || fields.insert(k.clone(), (v, optional)).is_some() {
                        return Err(format!("invalid field {k}"));
                    }
                    if self.eat("}") {
                        break;
                    }
                    self.need(",")?;
                }
            }
            Record(fields)
        } else {
            let n = self.name()?;
            if n == "ArrayRef" || n == "HashRef" {
                self.need("[")?;
                let elem = self.ty()?;
                self.need("]")?;
                if elem == Void {
                    return Err("Void is not a value".into());
                }
                if n == "ArrayRef" {
                    elem.array()
                } else {
                    Hash(Box::new(elem))
                }
            } else if self.vars.contains(&n) {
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

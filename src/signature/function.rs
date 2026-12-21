//! Functions, callbacks and the judgments in a where clause.
use super::*;
impl Parser<'_> {
    pub(super) fn judgment(&mut self) -> Parse<Judgment> {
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
                if self.s.trim().is_empty() || self.s.trim_start().starts_with(',') {
                    return Ok(Judgment::Predicate(name, args));
                }
                // The left operand of a subtype claim can be a type application.
            }
        }
        self.s = start;
        let left = self.value_type()?;
        self.need("<:")?;
        Ok(Judgment::Subtype(left, self.value_type()?))
    }
    pub(super) fn function(&mut self, mut args: Vec<Ty>) -> Parse<Sig> {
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
        if self.depth == 0 {
            self.binding = false;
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
}

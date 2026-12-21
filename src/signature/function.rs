//! Functions, callbacks and the judgments in a where clause.
use super::*;
impl Parser<'_> {
    fn effects(&mut self) -> Parse<Effects> {
        let mut row = Effects::default();
        if !self.eat("[") {
            let name = self.name()?;
            self.binder("!", &name)?;
            row.vars.insert(name);
        } else if !self.eat("]") {
            loop {
                if self.eat("..") {
                    let name = self.name()?;
                    self.binder("!", &name)?;
                    if self.binding && !row.vars.is_empty() {
                        return Err("ambiguous input effect row".into());
                    }
                    row.vars.insert(name);
                } else {
                    let name = self.name()?;
                    if !name.starts_with(|c: char| c.is_ascii_uppercase()) {
                        return Err("expected uppercase effect label".into());
                    }
                    row.labels.insert(name);
                }
                if self.eat("]") {
                    break;
                }
                self.need(",")?;
            }
        }
        Ok(row)
    }
    pub(super) fn argument(&mut self) -> Parse<Ty> {
        if self.eat("!") {
            Ok(EffectSet(self.effects()?))
        } else {
            self.value_type()
        }
    }
    pub(super) fn judgment(&mut self) -> Parse<Judgment> {
        if self.eat("!") {
            let a = self.effects()?;
            self.need("<:")?;
            self.need("!")?;
            return Ok(Judgment::Effects(Some(a), Some(self.effects()?)));
        }
        let start = self.s;
        if let Ok(name) = self.name() {
            if self.eat("(") {
                if !name.starts_with(|c: char| c.is_ascii_uppercase()) {
                    return Err("predicate names must start with an uppercase letter".into());
                }
                let mut args = vec![self.argument()?];
                while self.eat(",") {
                    args.push(self.argument()?);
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
        let effects = if self.eat("!") {
            Some(self.effects()?)
        } else {
            None
        };
        Ok(Sig {
            requires: vec![],
            vars: vec![],
            args,
            ret,
            effects,
        })
    }
}

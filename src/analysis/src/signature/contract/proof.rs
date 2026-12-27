//! Bidirectional checking for implication introduction and elimination.
//! Proof expressions have no Perl parse or execution path.
use super::*;

const OUTSIDE: &str = "expression outside the proof language";

pub(crate) fn proof(raw: &str, expected: &Ty) -> Parse<()> {
    let names = Names::new();
    let mut p = Parser::new(raw, &names);
    p.proof_term(Some(expected))?;
    p.end()
}

pub(crate) fn named_proof(header: &str, body: &str, vars: &[String]) -> Parse<Ty> {
    let names = Names::new();
    let mut p = parser(header, &names, vars);
    p.need("(")?;
    let mut args = vec![];
    if !p.eat(")") {
        loop {
            p.need("$")?;
            let name = p.name()?;
            p.need(":")?;
            let ty = p.contract()?;
            p.bind_proof(0, name, &ty)?;
            args.push(ty);
            if p.eat(")") {
                break;
            }
            p.need(",")?;
        }
    }
    p.need(":")?;
    let ret = p.contract()?;
    p.end()?;
    let mut b = Parser::new(body, &names);
    b.locals = p.locals;
    b.proof_body(&ret)?;
    b.end()?;
    Ok(Fn(Box::new(Sig {
        implicit_args: false,
        vars: vec![],
        requires: vec![],
        args,
        ret,
        effects: None,
    })))
}

impl Parser<'_> {
    fn bind_proof(&mut self, mark: usize, name: String, ty: &Ty) -> Parse<()> {
        if self.locals[mark..].iter().any(|(v, _)| *v == name) {
            return Err("duplicate proof parameter".into());
        }
        self.locals.push((name, ty.clone()));
        Ok(())
    }

    fn proof_body(&mut self, expected: &Ty) -> Parse<()> {
        self.need("{")?;
        self.proof_term(Some(expected))?;
        self.eat(";");
        if !self.eat("}") {
            return Err(OUTSIDE.into());
        }
        Ok(())
    }

    fn proof_term(&mut self, expected: Option<&Ty>) -> Parse<Ty> {
        if self.depth >= 48 {
            return Err("proof nesting limit".into());
        }
        self.depth += 1;
        let mut ty = if self.eat("def") {
            let Some(Fn(sig)) = expected else {
                return Err("expected implication".into());
            };
            self.need("(")?;
            let mark = self.locals.len();
            for (i, param) in sig.args.iter().enumerate() {
                if i > 0 {
                    self.need(",")?;
                }
                self.need("$")?;
                let name = self.name()?;
                self.bind_proof(mark, name, param)?;
            }
            self.need(")")?;
            self.proof_body(&sig.ret)?;
            self.locals.truncate(mark);
            Fn(sig.clone())
        } else if self.eat("$") {
            let name = self.name()?;
            self.locals
                .iter()
                .rev()
                .find(|(n, _)| *n == name)
                .map(|(_, ty)| ty.clone())
                .ok_or("unbound proof variable")?
        } else if self.eat("(") {
            let t = self.proof_term(expected)?;
            if !self.eat(")") {
                return Err(OUTSIDE.into());
            }
            t
        } else {
            return Err(OUTSIDE.into());
        };
        while self.eat("->") {
            let Fn(sig) = ty else {
                return Err("proof is not a function".into());
            };
            self.need("(")?;
            for (i, param) in sig.args.iter().enumerate() {
                if i > 0 && !self.eat(",") || self.s.trim_start().starts_with(')') {
                    return Err("proof argument count".into());
                }
                self.proof_term(Some(param))?;
            }
            if !self.eat(")") {
                return Err("proof argument count".into());
            }
            ty = sig.ret;
        }
        self.depth -= 1;
        if expected.is_some_and(|want| *want != ty) {
            return Err("proof type mismatch".into());
        }
        Ok(ty)
    }
}

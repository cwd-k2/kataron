//! Effect expressions share the type parser's binder scope and nesting
//! budget. Only this module interprets effect operators and named rows.
use super::*;

pub(crate) fn effect(s: &str, names: &Names, vars: &[String]) -> Parse<Effects> {
    let mut p = parser(s, names, vars);
    let e = p.effect_union()?;
    p.end()?;
    Ok(e)
}

impl Parser<'_> {
    pub(super) fn effect_union(&mut self) -> Parse<Effects> {
        let mut total = self.effect_product()?;
        while self.eat("|") {
            total.extend(&self.effect_product()?)
        }
        Ok(total)
    }
    fn effect_product(&mut self) -> Parse<Effects> {
        let mut result = self.effect_atom()?;
        loop {
            let intersection = self.eat("&");
            if !intersection && !self.eat("-") {
                break;
            }
            let rhs = self.effect_atom()?;
            result = result.product(rhs, intersection);
            if result.cost() > 1024 {
                return Err("effect expression limit".into());
            }
        }
        Ok(result)
    }
    fn effect_atom(&mut self) -> Parse<Effects> {
        if self.eat("(") {
            if self.depth >= 48 {
                return Err("effect nesting limit".into());
            }
            self.depth += 1;
            let e = self.effect_union()?;
            self.need(")")?;
            self.depth -= 1;
            return Ok(e);
        }
        let key = self.qualified()?;
        if let Some(Definition {
            body: Static(s),
            params,
            ..
        }) = self.names.get(&key)
            && let Term::EffectFunction(body) = s.as_ref()
        {
            if self.depth >= 48 {
                return Err("effect nesting limit".into());
            }
            self.depth += 1;
            let close = self.arguments()?;
            let bound = self.effect_union()?;
            self.need(close)?;
            let mut local = self.names.clone();
            local.remove(&key);
            local.insert(params[0][1..].into(), EffectSet(bound).into());
            let mut p = parser(body, &local, &[]);
            p.depth = self.depth;
            let result = p.effect_union()?;
            p.end()?;
            self.depth -= 1;
            return Ok(result);
        }
        Ok(if self.vars.contains(&format!("!{key}")) {
            Effects::variable(key)
        } else if key == "Pure" {
            Effects::default()
        } else if let Some(Definition {
            body: EffectSet(row),
            params,
            ..
        }) = self.names.get(&key)
        {
            if !params.is_empty() {
                let close = self.arguments()?;
                let mut bindings = Bindings::new();
                for (i, name) in params.iter().enumerate() {
                    if !name.starts_with('!') {
                        return Err("expected effect binder".into());
                    }
                    if i > 0 {
                        self.need(",")?
                    }
                    bindings.insert(name.clone(), EffectSet(self.effect_union()?));
                }
                self.need(close)?;
                return row
                    .subst(&bindings)
                    .ok_or_else(|| "unbound effect variable".into());
            }
            row.clone()
        } else if self.vars.contains(&key)
            || primitive(&key).is_some()
            || self.names.contains_key(&key)
            || !key.starts_with(|c: char| c.is_ascii_uppercase())
        {
            return Err(format!("expected an effect, got {key}"));
        } else {
            Effects::label(&key)
        })
    }
}

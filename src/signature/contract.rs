//! Static contracts. Binders are kinded before entering the common type
//! algebra. Effects and rows use the same substitutions as inferred calls.
use super::*;
use crate::syntax::Header;
use crate::types::{Bindings, Definition, Static as Term};
fn parser<'a>(s: &'a str, names: &'a Names, vars: &[String]) -> Parser<'a> {
    let mut p = Parser::new(s, names);
    p.vars = vars.to_vec();
    p
}
pub(crate) fn parameters(groups: &[String]) -> Parse<Vec<String>> {
    let mut vars = vec![];
    for g in groups {
        for param in g.split(',') {
            let (name, kind) = param.split_once(':').ok_or("expected name: kind")?;
            let name = name.trim();
            let prefix = match kind.trim() {
                "Type" => "",
                "Type -> Type" => "^",
                "Prop" => "?",
                "Effect" => "!",
                "Row" => "..",
                k => return Err(format!("unsupported parameter kind {k}")),
            };
            if !crate::rules::identifier(name)
                || vars
                    .iter()
                    .any(|v: &String| v.trim_start_matches(['!', '.', '^', '?']) == name)
            {
                return Err(format!("invalid or duplicate parameter {name}"));
            }
            vars.push(format!("{prefix}{name}"))
        }
    }
    Ok(vars)
}
pub(crate) fn value(s: &str, names: &Names, vars: &[String]) -> Parse<Ty> {
    let mut p = parser(s, names, vars);
    let t = p.contract()?;
    p.end()?;
    Ok(t)
}
pub(crate) fn effect(s: &str, names: &Names, vars: &[String]) -> Parse<Effects> {
    let mut p = parser(s, names, vars);
    let e = p.effect_union()?;
    p.end()?;
    Ok(e)
}
pub(crate) fn goals(s: &str, names: &Names, vars: &[String]) -> Parse<Vec<Judgment>> {
    let mut p = parser(s, names, vars);
    let mut result = vec![];
    loop {
        let key = p.qualified()?;
        p.need("<")?;
        let goal = match key.as_str() {
            "IsSubtype" => {
                let a = p.contract()?;
                p.need(",")?;
                Judgment::Subtype(a, p.contract()?)
            }
            "IsSubset" => {
                let a = p.effect_union()?;
                p.need(",")?;
                Judgment::Effects(Some(a), Some(p.effect_union()?))
            }
            _ => {
                let mut args = vec![];
                loop {
                    let saved = p.s;
                    let e = p.name().is_ok_and(|v| {
                        p.vars.contains(&format!("!{v}"))
                            || matches!(names.get(&v).map(|d| &d.body), Some(EffectSet(_)))
                    });
                    p.s = saved;
                    let ctor = ["ArrayRef", "HashRef", "ScalarRef"].iter().any(|n| {
                        p.s.trim_start()
                            .strip_prefix(n)
                            .is_some_and(|tail| tail.trim_start().starts_with([',', '>']))
                    });
                    args.push(if ctor {
                        Named(p.name()?)
                    } else if e {
                        EffectSet(p.effect_union()?)
                    } else {
                        p.contract()?
                    });
                    if !p.eat(",") {
                        break;
                    }
                }
                Judgment::Predicate(key, args)
            }
        };
        if let Judgment::Predicate(name, args) = &goal {
            if let Some(Definition {
                body: Static(term),
                params,
            }) = names.get(name)
            {
                if let Term::Proposition(gs) = term.as_ref() {
                    if args.len() != params.len() {
                        return Err(format!("wrong arity for {name}"));
                    }
                    let bindings = params.iter().cloned().zip(args.iter().cloned()).collect();
                    result.extend(gs.iter().map(|g| g.subst(&bindings)))
                } else {
                    return Err(format!("{name} is not a proposition"));
                }
            } else {
                result.push(goal)
            }
        } else {
            result.push(goal)
        }
        p.need(">")?;
        if !p.eat("&") && !p.eat(",") {
            break;
        }
    }
    p.end()?;
    Ok(result)
}
pub(crate) fn signature(h: &Header, names: &Names, outer: &[String]) -> Parse<Sig> {
    let mut binders = vec![];
    let mut derived = vec![];
    for group in &h.binders {
        for binding in group.split(',') {
            let (v, kind) = binding.split_once(':').ok_or("expected name: kind")?;
            let mut base = None;
            for part in kind.split('&') {
                if let Some(Static(s)) = names.get(part.trim()).map(|d| &d.body) {
                    if let Term::Kind(k, p) = s.as_ref() {
                        if base.replace(k).is_some_and(|old| old != k) {
                            return Err("incompatible kinds".into());
                        }
                        derived.push(p.replace("$_", v.trim()));
                    }
                } else if kind.contains('&') {
                    return Err("unknown kind in intersection".into());
                }
            }
            binders.push(if let Some(k) = base {
                format!("{v}: {k}")
            } else {
                binding.into()
            });
        }
    }
    let vars = parameters(&binders)?;
    let mut scope = outer.to_vec();
    scope.extend(vars.clone());
    let mut requires = vec![];
    for clause in h.premises.iter().chain(&derived) {
        if clause.contains('$') {
            requires.push(Judgment::Condition(clause.clone()))
        } else {
            requires.extend(goals(clause, names, &scope)?)
        }
    }
    let args = h
        .args
        .iter()
        .map(|arg| match arg {
            Some(s) => input(value(s, names, &scope)?),
            None => Ok(Unknown),
        })
        .collect::<Parse<_>>()?;
    let ret = h
        .result
        .as_ref()
        .map(|s| value(s, names, &scope))
        .transpose()?
        .unwrap_or(Unknown);
    let effects = h
        .effects
        .as_ref()
        .filter(|s| *s != "AnyEffect")
        .map(|s| effect(s, names, &scope))
        .transpose()?;
    Ok(Sig {
        vars,
        requires,
        args,
        ret,
        effects,
    })
}
fn input(t: Ty) -> Parse<Ty> {
    if t == Void {
        Err("Void is only a return contract".into())
    } else {
        Ok(t)
    }
}
impl Parser<'_> {
    fn qualified(&mut self) -> Parse<String> {
        let mut name = self.name()?;
        while self.eat("::") {
            name.push_str("::");
            name.push_str(&self.name()?)
        }
        Ok(name)
    }
    fn effect_union(&mut self) -> Parse<Effects> {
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
            if !result.vars.is_empty() || !rhs.vars.is_empty() {
                return Err("effect subtraction and intersection require concrete bounds".into());
            }
            result
                .labels
                .retain(|v| rhs.labels.contains(v) == intersection);
        }
        Ok(result)
    }
    fn effect_atom(&mut self) -> Parse<Effects> {
        let key = self.qualified()?;
        if let Some(Definition {
            body: Static(s),
            params,
        }) = self.names.get(&key)
        {
            if let Term::EffectFunction(body) = s.as_ref() {
                if self.depth >= 48 {
                    return Err("effect nesting limit".into());
                }
                self.depth += 1;
                self.need("<")?;
                let bound = self.effect_union()?;
                self.need(">")?;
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
        }
        Ok(if self.vars.contains(&format!("!{key}")) {
            Effects {
                vars: std::collections::BTreeSet::from([key]),
                ..Default::default()
            }
        } else if key == "Pure" {
            Effects::default()
        } else if let Some(Definition {
            body: EffectSet(row),
            params,
        }) = self.names.get(&key)
        {
            if !params.is_empty() {
                return Err(format!("{key} expects effect arguments"));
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
    fn contract(&mut self) -> Parse<Ty> {
        if self.depth >= 48 {
            return Err("type nesting limit".into());
        }
        self.depth += 1;
        let mut t = self.intersection()?;
        while self.eat("|") {
            t = input(t)?.join(input(self.intersection()?)?)
        }
        self.depth -= 1;
        Ok(t)
    }
    fn intersection(&mut self) -> Parse<Ty> {
        let mut t = self.static_atom()?;
        while self.eat("&") {
            let other = self.static_atom()?;
            t = match (t, other) {
                (Record(mut a), Record(b)) => {
                    for (k, v) in b {
                        if a.insert(k.clone(), v.clone()).is_some_and(|old| old != v) {
                            return Err(format!("conflicting field {k}"));
                        }
                    }
                    Record(a)
                }
                (Constraint(a, p), Constraint(b, q)) if a == b => {
                    Constraint(a, format!("{p} && {q}"))
                }
                (a, b) if a == b => a,
                (a, b) => return Err(format!("unsupported intersection of {a} and {b}")),
            }
        }
        Ok(t)
    }
    fn static_atom(&mut self) -> Parse<Ty> {
        let base = if self.eat("+") {
            self.need("{")?;
            let mut fields = Fields::new();
            let mut row = None;
            while !self.eat("}") {
                if self.eat("..") {
                    let name = self.name()?;
                    if !self.vars.contains(&format!("..{name}")) {
                        return Err(format!("unbound row {name}"));
                    }
                    row = Some(name);
                    self.need("}")?;
                    break;
                }
                let key = self.name()?;
                let opt = self.eat("?");
                self.need(":")?;
                let ty = input(self.contract()?)?;
                if fields.insert(key.clone(), (ty, opt)).is_some() {
                    return Err(format!("duplicate field {key}"));
                }
                if !self.eat(",") {
                    self.need("}")?;
                    break;
                }
            }
            match row {
                Some(r) => Open(fields, r),
                None => Record(fields),
            }
        } else if self.s.trim_start().starts_with(['<', '[', '(']) {
            self.callback()?
        } else {
            let name = self.qualified()?;
            if self.vars.contains(&name) {
                Var(name)
            } else if self.vars.contains(&format!("^{name}")) {
                self.need("<")?;
                let arg = self.contract()?;
                self.need(">")?;
                Apply(format!("^{name}"), Box::new(arg))
            } else if name == "ValidationError" {
                Named(name)
            } else if let Some(t) = primitive(&name) {
                t
            } else if matches!(
                name.as_str(),
                "ArrayRef" | "Array" | "HashRef" | "Hash" | "ScalarRef" | "Tuple" | "TupleRef"
            ) {
                self.need("<")?;
                let mut args = vec![];
                loop {
                    args.push(input(self.contract()?)?);
                    if self.eat(">") {
                        break;
                    }
                    self.need(",")?;
                }
                match name.as_str() {
                    "Tuple" => Tuple(args),
                    "TupleRef" => TupleRef(args),
                    _ if args.len() != 1 => return Err(format!("{name} expects one argument")),
                    "Array" | "ArrayRef" => args.remove(0).array(),
                    "ScalarRef" => ScalarRef(Box::new(args.remove(0))),
                    _ => Hash(Box::new(args.remove(0))),
                }
            } else {
                let def = self
                    .names
                    .get(&name)
                    .ok_or_else(|| format!("unknown type {name}"))?;
                if matches!(def.body, EffectSet(_) | Static(_)) {
                    return Err(format!("{name} is an effect"));
                }
                if def.params.is_empty() {
                    def.body.clone()
                } else {
                    self.need("<")?;
                    let mut bindings = Bindings::new();
                    for (i, v) in def.params.iter().enumerate() {
                        if i > 0 {
                            self.need(",")?
                        }
                        let arg = if v.starts_with('^') {
                            self.constructor()?
                        } else if v.starts_with('!') {
                            EffectSet(self.effect_union()?)
                        } else if v.starts_with("..") {
                            let row = self.name()?;
                            if !self.vars.contains(&format!("..{row}")) {
                                return Err(format!("unbound row {row}"));
                            }
                            Open(Fields::new(), row)
                        } else {
                            input(self.contract()?)?
                        };
                        bindings.insert(v.clone(), arg);
                    }
                    self.need(">")?;
                    let t = def.instantiate(&bindings)?;
                    if t.uncertain() {
                        return Err(format!("could not instantiate {name}"));
                    }
                    t
                }
            }
        };
        if self.eat("{") {
            let mut depth = 0;
            let end = self
                .s
                .find(|c: char| match c {
                    '{' => {
                        depth += 1;
                        false
                    }
                    '}' if depth == 0 => true,
                    '}' => {
                        depth -= 1;
                        false
                    }
                    _ => false,
                })
                .ok_or("unterminated refinement")?;
            let (predicate, rest) = (&self.s[..end], &self.s[end + 1..]);
            if predicate.trim().is_empty() {
                return Err("empty refinement".into());
            }
            self.s = rest;
            let mut predicate = predicate.trim().to_string();
            if let Some(name) = predicate.strip_suffix("($_)") {
                if let Some(Static(t)) = self.names.get(name).map(|d| &d.body) {
                    if let Term::Predicate(domain, body) = t.as_ref() {
                        if domain.accepts(&base) != crate::types::Verdict::Ok {
                            return Err("wrong predicate domain".into());
                        }
                        predicate = body.clone();
                    }
                }
            }
            Ok(Constraint(Box::new(input(base)?), predicate))
        } else {
            Ok(base)
        }
    }
    fn constructor(&mut self) -> Parse<Ty> {
        let name = self.name()?;
        let f = if name == "def" {
            self.need("<")?;
            let (s, rest) = self.s.split_once('>').ok_or("expected >")?;
            let params = parameters(&[s.into()])?;
            self.s = rest;
            self.need("{")?;
            let old = self.vars.len();
            self.vars.extend(params.clone());
            let body = self.contract()?;
            self.vars.truncate(old);
            self.need("}")?;
            Definition { params, body }
        } else if matches!(name.as_str(), "ArrayRef" | "HashRef" | "ScalarRef") {
            let t = Var("A".into());
            Definition {
                params: vec!["A".into()],
                body: match name.as_str() {
                    "ArrayRef" => t.array(),
                    "HashRef" => Hash(Box::new(t)),
                    _ => ScalarRef(Box::new(t)),
                },
            }
        } else {
            self.names
                .get(&name)
                .ok_or_else(|| format!("unknown constructor {name}"))?
                .clone()
        };
        if f.params.len() != 1
            || f.params[0].starts_with(['!', '.', '^', '?'])
            || matches!(f.body, Static(_) | EffectSet(_))
        {
            return Err("expected Type -> Type".into());
        }
        Ok(Constructor(Box::new(f)))
    }
    fn callback(&mut self) -> Parse<Ty> {
        let vars = if self.eat("<") {
            let (params, rest) = self.s.split_once('>').ok_or("missing >")?;
            self.s = rest;
            parameters(&[params.into()])?
        } else {
            vec![]
        };
        let old = self.vars.len();
        self.vars.extend(vars.clone());
        let explicit = self.eat("[");
        let effects = if explicit {
            let e = if self.eat("AnyEffect") {
                None
            } else {
                Some(self.effect_union()?)
            };
            self.need("]")?;
            e
        } else {
            None
        };
        self.need("(")?;
        let mut args = vec![];
        while !self.eat(")") {
            if self.eat("$") {
                self.name()?;
                self.need(":")?
            }
            args.push(input(self.contract()?)?);
            if !self.eat(",") {
                self.need(")")?;
                break;
            }
        }
        if !explicit && vars.is_empty() && args.len() == 1 && !self.s.trim_start().starts_with("->")
        {
            return Ok(args.remove(0));
        }
        self.need("->")?;
        let ret = self.contract()?;
        self.vars.truncate(old);
        Ok(Fn(Box::new(Sig {
            args,
            ret,
            effects,
            vars,
            requires: vec![],
        })))
    }
}

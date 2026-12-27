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
pub(crate) fn qualified_prefix(source: &str) -> Option<String> {
    Parser::new(source, &Names::new()).qualified().ok()
}

pub(crate) fn arity(kind: &str) -> Option<usize> {
    let (input, output) = kind.split_once("->")?;
    if output.trim() != "Type" {
        return None;
    }
    let input = input.trim();
    let params = super::parts(
        input
            .strip_prefix('(')
            .and_then(|v| v.strip_suffix(')'))
            .unwrap_or(input),
        ",",
    );
    params.iter().all(|s| *s == "Type").then_some(params.len())
}
pub(crate) fn parameters(groups: &[String]) -> Parse<Vec<String>> {
    let mut vars = vec![];
    for g in groups {
        for param in super::parts(g, ",") {
            let (name, kind) = param.split_once(':').ok_or("expected name: kind")?;
            let name = name.trim();
            let prefix_owned;
            let prefix = match kind.trim() {
                "Type" => "",
                k if arity(k).is_some() => {
                    prefix_owned = "^".repeat(arity(k).unwrap());
                    prefix_owned.as_str()
                }
                "Prop" => "?",
                "Effect" => "!",
                "Row" => "..",
                k => return Err(format!("unsupported parameter kind {k}")),
            };
            if !crate::source::identifier(name)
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
// An interface can publish a hash read operation without making the
// underlying storage available to structural types or constructors.
pub(crate) fn hash_reader(s: &str, names: &Names, vars: &[String]) -> Parse<Option<Ty>> {
    let mut p = parser(s, names, vars);
    if !p.eat("{") || !p.eat("readonly") || !p.eat("[") {
        return Ok(None);
    }
    p.need("Str")?;
    p.need("]")?;
    p.need(":")?;
    let value = input(p.contract()?)?;
    p.need("}")?;
    p.end()?;
    proven(value, &p.obligations).map(Some)
}

pub fn value(s: &str, names: &Names, vars: &[String]) -> Parse<Ty> {
    let (ty, req) = constrained(s, names, vars)?;
    proven(ty, &req)
}

fn proven(ty: Ty, req: &[Judgment]) -> Parse<Ty> {
    if let Some(g) = req.first() {
        return Err(format!("type requires proof of {}", g.notation()));
    }
    Ok(ty)
}
pub(crate) fn constrained(s: &str, names: &Names, vars: &[String]) -> Parse<(Ty, Vec<Judgment>)> {
    let mut p = parser(s, names, vars);
    let t = p.contract()?;
    p.end()?;
    Ok((t, p.obligations))
}
pub(crate) fn effect(s: &str, names: &Names, vars: &[String]) -> Parse<Effects> {
    let mut p = parser(s, names, vars);
    let e = p.effect_union()?;
    p.end()?;
    Ok(e)
}
pub(crate) fn goals(s: &str, names: &Names, vars: &[String]) -> Parse<Vec<Judgment>> {
    formula(s, names, vars, 0)
}
fn formula(s: &str, names: &Names, vars: &[String], depth: u8) -> Parse<Vec<Judgment>> {
    if depth >= 40 {
        return Err("logical nesting limit".into());
    }
    let s = s.trim();
    let nested = |part: &str| formula(part, names, vars, depth + 1);
    for ops in ["|", "&,"] {
        let parts = super::parts(s, ops);
        if parts.len() > 1 {
            let arms = parts.into_iter().map(nested).collect::<Parse<Vec<_>>>()?;
            return Ok(if ops == "|" {
                vec![Judgment::Or(arms)]
            } else {
                arms.into_iter().flatten().collect()
            });
        }
    }
    if let Some(inner) = s.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        return nested(inner);
    }
    if let Some(body) = s.strip_prefix("Implies<").and_then(|s| s.strip_suffix('>')) {
        let parts = super::parts(body, ",");
        let [a, b] = parts.as_slice() else {
            return Err("expected two propositions".into());
        };
        return Ok(vec![Judgment::Implies(nested(a)?, nested(b)?)]);
    }
    if let Some((name, v)) = s.strip_suffix(')').and_then(|s| s.split_once('('))
        && let Some(Static(t)) = names.get(name.trim()).map(|d| &d.body)
        && let Term::Predicate(domain, p) = t.as_ref()
    {
        let v = v.trim();
        let literal = if v.parse::<i128>().is_ok() {
            Int
        } else if v.len() >= 2
            && v.starts_with(['\'', '"'])
            && v.as_bytes().first() == v.as_bytes().last()
        {
            Str
        } else {
            return Err("expected literal predicate argument".into());
        };
        if domain.accepts(&literal) != crate::types::Verdict::Ok {
            return Err("wrong predicate domain".into());
        }
        return Ok(vec![Judgment::Decision(name.into(), p.clone(), v.into())]);
    }
    if let Some(Static(t)) = names.get(s).map(|d| &d.body)
        && let Term::Proposition(gs) = t.as_ref()
    {
        return Ok(gs.clone());
    }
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
                        v == "Pure"
                            || p.vars.contains(&format!("!{v}"))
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
                    } else if e || key == "IsDisjoint" && matches!(args.first(), Some(EffectSet(_)))
                    {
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
                ..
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
    result.extend(p.obligations);
    Ok(result)
}
pub fn signature(h: &Header, names: &Names, outer: &[String], interface: bool) -> Parse<Sig> {
    let mut binders = vec![];
    let mut derived = vec![];
    for group in &h.binders {
        for binding in super::parts(group, ",") {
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
    let mut parse_type = |s: &str, result: bool| -> Parse<Ty> {
        let mut p = parser(s, names, &scope);
        let ty = if interface && result {
            p.interface_result()?
        } else {
            p.contract()?
        };
        p.end()?;
        let goals = p.obligations;
        for goal in goals {
            if !requires.contains(&goal) {
                requires.push(goal)
            }
        }
        if matches!(ty, Storage(_)) {
            return Err("a container parameter requires a reference".into());
        }
        Ok(ty)
    };
    let args = h
        .args
        .iter()
        .map(|arg| match arg {
            Some(s)
                if interface
                    && s.trim() == "Interpolated"
                    && !names.contains_key("Interpolated") =>
            {
                Ok(Interpolated)
            }
            Some(s) => input(parse_type(s, false)?),
            None => Ok(Unknown),
        })
        .collect::<Parse<_>>()?;
    let ret = h
        .result
        .as_ref()
        .map(|s| parse_type(s, true))
        .transpose()?
        .unwrap_or(Unknown);
    let effects = h
        .effects
        .as_ref()
        .filter(|s| *s != "AnyEffect")
        .map(|s| effect(s, names, &scope))
        .transpose()?;
    Ok(Sig {
        implicit_args: false,
        vars,
        requires,
        args,
        ret,
        effects,
    })
}
fn input(t: Ty) -> Parse<Ty> {
    if matches!(t, Storage(_)) {
        Err("container storage cannot occupy a scalar slot".into())
    } else if t == Void {
        Err("Void is only a return contract".into())
    } else {
        Ok(t)
    }
}
impl Parser<'_> {
    // Context is a return convention, never a value that can escape into
    // a parameter, a record field or a runtime validator.
    fn interface_result(&mut self) -> Parse<Ty> {
        let start = self.s;
        if !self.eat("Context") || !self.eat("<") {
            self.s = start;
            return self.contract();
        }
        let scalar = input(self.contract()?)?;
        if matches!(scalar, Tuple(_)) {
            return Err("Context requires one scalar result".into());
        }
        self.need(",")?;
        let list = match self.contract()? {
            Storage(t) if matches!(*t, Array(_)) => *t,
            t @ Tuple(_) => t,
            _ => return Err("Context requires Array or Tuple in list context".into()),
        };
        self.need(">")?;
        Ok(kataron_types::contexts(scalar, list))
    }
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
                self.need("<")?;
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
                self.need(">")?;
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
            t = t.meet(other);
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
                // A dotted key is a single Perl hash entry. Only record
                // fields accept this spelling, never type or row names.
                let mut key = self.name()?;
                while self.s.starts_with('.') {
                    self.s = &self.s[1..];
                    if self.s.starts_with(char::is_whitespace) {
                        return Err("expected a field segment".into());
                    }
                    key.push('.');
                    key.push_str(&self.name()?);
                }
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
            } else if let Some(key) = self
                .vars
                .iter()
                .find(|v| v.starts_with('^') && v.trim_start_matches('^') == name)
                .cloned()
            {
                self.need("<")?;
                let mut args = vec![];
                for i in 0..key.len() - name.len() {
                    if i > 0 {
                        self.need(",")?
                    }
                    args.push(self.contract()?);
                }
                self.need(">")?;
                Apply(key, args)
            } else if matches!(name.as_str(), "ValidationError" | "IO::Handle") {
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
                    "Array" => Storage(Box::new(args.remove(0).array())),
                    "Hash" => Storage(Box::new(Hash(Box::new(args.remove(0))))),
                    "ArrayRef" => args.remove(0).array(),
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
                if def.params.is_empty()
                    || (matches!(name.as_str(), "__PACKAGE__" | "__CLASS__")
                        && !self.s.trim_start().starts_with('<'))
                {
                    self.obligations.extend(def.requires.clone());
                    def.body.clone()
                } else {
                    self.need("<")?;
                    let mut bindings = Bindings::new();
                    for (i, v) in def.params.iter().enumerate() {
                        if i > 0 {
                            self.need(",")?
                        }
                        let arg = if v.starts_with('^') {
                            self.constructor(v.bytes().take_while(|b| *b == b'^').count())?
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
                    self.obligations
                        .extend(def.requires.iter().map(|g| g.subst(&bindings)));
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
            if let Some(name) = predicate.strip_suffix("($_)")
                && let Some(Static(t)) = self.names.get(name).map(|d| &d.body)
                && let Term::Predicate(domain, body) = t.as_ref()
            {
                if domain.accepts(&base) != crate::types::Verdict::Ok {
                    return Err("wrong predicate domain".into());
                }
                predicate = body.clone();
            }
            Ok(Constraint(Box::new(input(base)?), predicate))
        } else {
            Ok(base)
        }
    }
    fn constructor(&mut self, arity: usize) -> Parse<Ty> {
        let name = self.qualified()?;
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
            Definition {
                params,
                body,
                requires: vec![],
            }
        } else if matches!(name.as_str(), "ArrayRef" | "HashRef" | "ScalarRef") {
            let t = Var("A".into());
            Definition {
                requires: vec![],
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
        if f.params.len() != arity
            || !f.requires.is_empty()
            || f.params.iter().any(|p| p.starts_with(['!', '.', '^', '?']))
            || matches!(f.body, Static(_) | EffectSet(_))
        {
            return Err(format!(
                "expected an unconstrained constructor of arity {arity}"
            ));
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
            implicit_args: false,
            args,
            ret,
            effects,
            vars,
            requires: vec![],
        })))
    }
}

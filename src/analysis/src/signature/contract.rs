//! Static contracts. Binders are kinded before entering the common type
//! algebra. Effects and rows use the same substitutions as inferred calls.
mod effects;
mod functions;
mod goals;
mod proof;
mod reduction;
pub(crate) use effects::effect;
pub(crate) use functions::type_definition;
pub(crate) use goals::goals;
pub(crate) use proof::{named_proof, proof};
pub(crate) use reduction::{classification, reduction};

use super::*;
use crate::syntax::Header;
use crate::types::{Definition, Static as Term};
fn parser<'a>(s: &'a str, names: &'a Names, vars: &[String]) -> Parser<'a> {
    let mut p = Parser::new(s, names);
    p.vars = vars.to_vec();
    p
}
pub(crate) fn value_group(header: &str) -> bool {
    Parser::new(header, &Names::new()).parameter_group().is_ok()
}

pub(crate) fn qualified_prefix(source: &str) -> Option<String> {
    Parser::new(source, &Names::new()).qualified().ok()
}

use crate::types::reduction::Kind;

// Generic Perl signatures also support row, effect and proof variables.
// Only type constructors with a single, nonempty type group can be inferred
// backwards from the shape of a Perl argument.
fn type_parameter(name: &str, kind: &Kind) -> Parse<String> {
    match kind {
        Kind::Type => Ok(name.into()),
        Kind::Arrow(sig)
            if sig.output == Kind::Type
                && !sig.inputs.is_empty()
                && sig.inputs.iter().all(|k| *k == Kind::Type) =>
        {
            Ok(format!("{}{name}", "^".repeat(sig.inputs.len())))
        }
        _ => Err(format!("expected type parameter, got {}", kind.label())),
    }
}
pub(crate) fn parameters(groups: &[String]) -> Parse<Vec<String>> {
    let mut vars = vec![];
    let mut seen = std::collections::BTreeSet::new();
    for g in groups {
        for param in super::parts(g, ",") {
            let (name, kind) = param.split_once(':').ok_or("expected name: kind")?;
            let name = name.trim();
            if !crate::source::identifier(name) || !seen.insert(name) {
                return Err(format!("invalid or duplicate parameter {name}"));
            }
            vars.push(match kind.trim() {
                "Prop" => format!("?{name}"),
                "Effect" => format!("!{name}"),
                "Row" => format!("..{name}"),
                k => type_parameter(
                    name,
                    &classification(k).ok_or_else(|| format!("unsupported parameter kind {k}"))?,
                )?,
            })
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

pub(crate) fn interface_result(s: &str) -> Parse<Ty> {
    let names = Names::new();
    let mut p = parser(s, &names, &[]);
    let t = p.interface_result()?;
    p.end()?;
    if matches!(t, Storage(_)) {
        return Err("container result requires a reference".into());
    }
    proven(t, &p.obligations)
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
            let start = self.s;
            let scalar = self.eat("$");
            let name = if scalar {
                format!("${}", self.name()?)
            } else {
                self.qualified()?
            };
            if let Some((_, ty)) = self.locals.iter().rev().find(|(n, _)| *n == name) {
                ty.clone()
            } else if self.vars.contains(&name) {
                Var(name)
            } else if let Some(key) = self
                .vars
                .iter()
                .find(|v| v.starts_with('^') && v.trim_start_matches('^') == name)
                .cloned()
            {
                let close = if scalar {
                    self.need("->")?;
                    self.need("(")?;
                    ")"
                } else {
                    self.arguments()?
                };
                let mut args = vec![];
                for i in 0..key.len() - name.len() {
                    if i > 0 {
                        self.need(",")?
                    }
                    args.push(self.contract()?);
                }
                self.need(close)?;
                Apply(key, args)
            } else if matches!(
                self.names.get(&name).and_then(|d| d.body.as_constant()),
                Some(crate::types::reduction::Value::Function(_))
            ) {
                self.s = start;
                let crate::types::reduction::Value::Type(ty) = self.computed_value()? else {
                    return Err(format!("expected a type from {name}"));
                };
                ty
            } else if crate::prelude::NOMINALS.contains(name.as_str()) {
                Named(name)
            } else if let Some(t) = primitive(&name) {
                t
            } else if matches!(
                name.as_str(),
                "ArrayRef" | "Array" | "HashRef" | "Hash" | "ScalarRef" | "Tuple" | "TupleRef"
            ) {
                let close = self.arguments()?;
                let mut args = vec![];
                loop {
                    args.push(input(self.contract()?)?);
                    if self.eat(close) {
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
                if def.group_ends.is_empty()
                    || (matches!(name.as_str(), "__PACKAGE__" | "__CLASS__")
                        && !self.s.trim_start().starts_with(['<', '(']))
                {
                    self.obligations.extend(def.requires.clone());
                    def.body.clone()
                } else {
                    let mut bindings = def.lexical_bindings();
                    for group in def.groups() {
                        let close = self.arguments()?;
                        if group.is_empty() && close != ")" {
                            return Err("expected ()".into());
                        }
                        for (i, v) in group.iter().enumerate() {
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
                        self.need(close)?;
                    }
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

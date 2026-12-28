//! One type abstraction for named, anonymous and inline definitions.
//! The same ordered parameter groups drive classification and application.
use super::*;
use crate::types::reduction::{Function, Value};

pub(crate) fn type_definition(
    params: Vec<String>,
    header: &str,
    rhs: &str,
    names: &Names,
    outer: &[String],
    block: bool,
) -> Parse<Definition> {
    let mut p = parser(header, names, outer);
    let (formals, groups) = p.formals(params)?;
    let kind = p.s.trim().strip_prefix(':').map(str::trim);
    if kind.is_none() {
        p.end()?;
    }
    let rhs = rhs.trim();
    let alias = if !block && groups.is_empty() && kind != Some("Type") {
        if rhs
            .strip_prefix("def")
            .is_some_and(|tail| tail.trim_start().starts_with(['<', '(']))
        {
            let mut lambda = parser(&rhs[3..], names, outer);
            let def = lambda.lambda()?;
            lambda.end()?;
            Some(def)
        } else if let Some(d) = names
            .get(rhs)
            .filter(|d| !d.group_ends.is_empty() && !matches!(d.body, Static(_) | EffectSet(_)))
        {
            Some(d.clone())
        } else {
            builtin_constructor(rhs)
        }
    } else {
        None
    };
    if let Some(def) = alias {
        if let Some(k) = kind
            && Function::structural(def.clone()).is_none_or(|f| Some(f.kind()) != classification(k))
        {
            return Err("kind mismatch".into());
        }
        return Ok(def);
    }
    if kind.is_some_and(|k| k != "Type") {
        return Err("expected a type function".into());
    }
    let mut p = parser(rhs, names, outer);
    let def = p.abstraction(formals, groups, block)?;
    p.end()?;
    Ok(def)
}

fn unary(name: &str) -> Option<fn(Ty) -> Ty> {
    Some(match name {
        "ArrayRef" => Ty::array,
        "HashRef" => |t| Hash(Box::new(t)),
        "ScalarRef" => |t| ScalarRef(Box::new(t)),
        "Array" => |t| Storage(Box::new(t.array())),
        "Hash" => |t| Storage(Box::new(Hash(Box::new(t)))),
        _ => return None,
    })
}

pub(super) fn aggregate(name: &str) -> bool {
    matches!(name, "Tuple" | "TupleRef") || unary(name).is_some()
}

pub(super) fn construct(name: &str, mut args: Vec<Ty>) -> Parse<Ty> {
    match name {
        "Tuple" => Ok(Tuple(args)),
        "TupleRef" => Ok(TupleRef(args)),
        _ if args.len() != 1 => Err(format!("{name} expects one argument")),
        _ => Ok(unary(name).ok_or("expected a type constructor")?(
            args.remove(0),
        )),
    }
}

pub(super) fn builtin_constructor(name: &str) -> Option<Definition> {
    let body = unary(name)?(Var("A".into()));
    if matches!(body, Storage(_)) {
        return None;
    }
    Some(Definition::new(vec!["A".into()], body, vec![]))
}

pub(super) fn static_constructor(
    name: &str,
    names: &Names,
) -> Option<std::sync::Arc<crate::types::reduction::Function>> {
    let def = builtin_constructor(name).or_else(|| {
        names
            .get(name)
            .filter(|d| !d.group_ends.is_empty())
            .cloned()
    })?;
    Function::structural(def)
}

impl Parser<'_> {
    pub(super) fn arguments(&mut self) -> Parse<&'static str> {
        if self.eat("(") {
            Ok(")")
        } else {
            self.need("<")?;
            Ok(">")
        }
    }

    fn formals(&mut self, mut params: Vec<String>) -> Parse<(Vec<String>, Vec<usize>)> {
        let mut groups = vec![];
        if !params.is_empty() {
            groups.push(params.len());
        }
        let mut seen = std::collections::BTreeSet::new();
        let bare = |s: &str| s.trim_start_matches(['!', '.', '^', '?']).to_owned();
        seen.extend(params.iter().map(|p| bare(p)));
        while self.s.trim_start().starts_with(['(', '<']) {
            for (name, kind) in self.parameter_group()? {
                let param = type_parameter(&name, &kind)?;
                if !seen.insert(bare(&param)) {
                    return Err(format!("duplicate parameter {param}"));
                }
                params.push(param);
            }
            groups.push(params.len());
        }
        Ok((params, groups))
    }
    pub(super) fn parameter_group(&mut self) -> Parse<Vec<(String, Kind)>> {
        let close = self.arguments()?;
        let mut args = vec![];
        if close == ")" && self.eat(close) {
            return Ok(args);
        }
        loop {
            let sigil = self.eat("$");
            let mut name = self.name()?;
            if !crate::source::identifier(&name) {
                return Err("invalid parameter name".into());
            }
            if sigil {
                name.insert(0, '$');
            }
            self.need(":")?;
            args.push((name, self.value_kind()?));
            if self.eat(close) {
                break;
            }
            self.need(",")?;
            if self.eat(close) {
                break;
            }
        }
        Ok(args)
    }

    fn lambda(&mut self) -> Parse<Definition> {
        let (params, groups) = self.formals(vec![])?;
        if groups.is_empty() {
            return Err("expected static parameters".into());
        }
        if self.eat(":") {
            self.need("Type")?;
        }
        self.abstraction(params, groups, true)
    }

    fn abstraction(
        &mut self,
        params: Vec<String>,
        group_ends: Vec<usize>,
        block: bool,
    ) -> Parse<Definition> {
        let outer = self.vars.len();
        let pending = self.obligations.len();
        let mark = self.locals.len();
        let enclosing = self.abstracting;
        self.abstracting |= !params.is_empty();
        self.vars.extend(params.iter().cloned());
        if block {
            self.need("{")?;
            while self.keyword("my") {
                self.need("$")?;
                let name = format!("${}", self.name()?);
                if self.locals[mark..].iter().any(|(v, _)| v == &name) {
                    return Err(format!("duplicate static binding {name}"));
                }
                self.need("=")?;
                let ty = self.contract()?;
                self.need(";")?;
                if !ty.within_budget() {
                    return Err("type expansion limit".into());
                }
                self.locals.push((name, ty));
            }
            self.keyword("return");
        }
        let body = self.contract()?;
        if !body.within_budget() {
            return Err("type expansion limit".into());
        }
        if block {
            self.eat(";");
            self.need("}")?;
        }
        self.abstracting = enclosing;
        self.vars.truncate(outer);
        self.locals.truncate(mark);
        Ok(Definition {
            captures: self.vars.clone(),
            group_ends,
            params,
            body,
            requires: self.obligations.split_off(pending),
        })
    }

    pub(super) fn keyword(&mut self, word: &str) -> bool {
        if let Some(tail) = self.s.trim_start().strip_prefix(word)
            && tail.starts_with(char::is_whitespace)
        {
            self.s = tail;
            return true;
        }
        false
    }

    pub(super) fn structural_lambda(&mut self) -> Parse<Option<std::sync::Arc<Function>>> {
        let mut nested = parser(self.s, self.names, &self.vars);
        nested.depth = self.depth;
        let Ok(def) = nested.lambda() else {
            return Ok(None);
        };
        let f = Function::structural(def).ok_or("expected unconstrained lambda")?;
        self.s = nested.s;
        Ok(Some(f))
    }

    pub(super) fn constructor(&mut self, arity: usize) -> Parse<Ty> {
        let start = self.s;
        let name = self.qualified()?;
        let f = if name == "def" {
            if let Some(f) = self.structural_lambda()? {
                Some(f)
            } else {
                self.s = start;
                match self.computed_value()? {
                    Value::Function(f) => Some(f),
                    _ => None,
                }
            }
        } else if let Some(Value::Function(f)) =
            self.names.get(&name).and_then(|d| d.body.as_constant())
        {
            Some(f.clone())
        } else {
            static_constructor(&name, self.names)
        };
        let f = f
            .filter(|f| f.inputs == vec![Kind::Type; arity] && f.output == Kind::Type)
            .ok_or_else(|| format!("expected an unconstrained constructor of arity {arity}"))?;
        Ok(Ty::constant(Value::Function(f)))
    }
}

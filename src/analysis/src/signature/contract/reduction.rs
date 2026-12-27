//! Elaborate first-order static terms. Both branches are checked here.
//! Reduction itself is independent of the source language and the workspace.
use super::*;
use crate::syntax::literal_rules::{self, Literal};
use crate::types::reduction::{
    Action, Function, Instruction, Kind, Pattern, Primitive, Template, Value,
};
use std::{collections::BTreeMap, sync::Arc};

fn lookup<'a>(names: &'a Names, name: &str) -> Option<&'a Term> {
    match &names.get(name)?.body {
        Static(v) if matches!(**v, Term::Constant(_) | Term::Function(_)) => Some(v),
        _ => None,
    }
}

pub(crate) fn reduction(
    name: &str,
    header: &str,
    rhs: &str,
    names: &Names,
    block: bool,
) -> Parse<Option<Ty>> {
    let rhs = rhs.trim();
    let alias = header.is_empty() && !block;
    if alias && let Some(term) = lookup(names, rhs) {
        return Ok(Some(Static(Box::new(term.clone()))));
    }
    let lambda = rhs
        .strip_prefix("def")
        .map(str::trim_start)
        .filter(|s| s.starts_with('('));
    let head = lambda
        .unwrap_or(header)
        .split('{')
        .next()
        .unwrap_or_default();
    let value_inputs = head.split([':', ',', ')']).any(|k| {
        matches!(
            k.trim(),
            "Int" | "Bool" | "Seq<Type>" | "Str" | "Rule" | "Goal"
        )
    });
    // A Type-only parameter list can still return a computed value.
    // Inspect the first expression, including named and anonymous blocks.
    let first = if block || lambda.is_some() {
        lambda
            .unwrap_or(rhs)
            .split_once('{')
            .map_or(rhs, |(_, body)| body.trim_start())
    } else {
        rhs
    };
    let first = first.strip_prefix("return ").unwrap_or(first).trim_start();
    let starts_value = first.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '\''))
        || first.starts_with("if ")
        || first.starts_with("if(")
        || first.starts_with("rule(")
        || first.starts_with("goal(")
        || qualified_prefix(first)
            .is_some_and(|n| lookup(names, &n).is_some() || n.starts_with("intrinsic::"));
    if !value_inputs && !starts_value {
        return Ok(None);
    }
    if header.starts_with(':')
        && !matches!(
            header[1..].trim(),
            "Int" | "Bool" | "Str" | "Type" | "Seq<Type>" | "Rule" | "Goal"
        )
    {
        return Ok(None);
    }
    let mut p = Parser::new(lambda.unwrap_or(header), names);
    let mut builder = Builder::default();
    let function = p.eat("(");
    if function && !p.eat(")") {
        loop {
            p.need("$")?;
            let name = p.name()?;
            p.need(":")?;
            let kind = p.value_kind()?;
            if builder.slots.insert(name, builder.kinds.len()).is_some()
                || builder.kinds.len() >= 16
            {
                return Err("invalid or duplicate static parameter".into());
            }
            builder.kinds.push(kind);
            if p.eat(")") {
                break;
            }
            p.need(",")?;
            if p.eat(")") {
                break;
            }
        }
    }
    let expected = p.eat(":").then(|| p.value_kind()).transpose()?;
    if lambda.is_none() {
        p.end()?;
        p.s = rhs;
    } else if !alias {
        return Err("unexpected lambda header".into());
    }
    let f = p.value_body(builder, block || lambda.is_some())?;
    p.end()?;
    if expected.is_some_and(|k| k != f.output) {
        return Err("wrong static result classification".into());
    }
    let term = if function {
        Term::Function(f)
    } else {
        match f.run(vec![])? {
            Value::Type(t) => return Ok(Some(t)),
            Value::Rule(mut c) => {
                if c.name.is_empty() {
                    c.name = name.into();
                }
                c.validate()?;
                Term::Rule(c)
            }
            Value::Goal(row) => Term::Goal(row),
            Value::Int(None) => return Err("integer overflow or undefined operation".into()),
            value => Term::Constant(value),
        }
    };
    Ok(Some(Static(Box::new(term))))
}

#[derive(Default)]
struct Builder {
    slots: BTreeMap<String, usize>,
    kinds: Vec<Kind>,
    code: Vec<Instruction>,
    cost: usize,
}
impl Builder {
    fn pattern(&self, lit: Literal<'_>, args: &mut Vec<usize>) -> Parse<Pattern> {
        Ok(match lit {
            Literal::Atom(s) => Pattern::Atom(s.into()),
            Literal::List(items) => Pattern::List(
                items
                    .into_iter()
                    .map(|t| self.pattern(t, args))
                    .collect::<Parse<_>>()?,
            ),
            Literal::Parameter(name) => {
                let i = *self
                    .slots
                    .get(name)
                    .ok_or_else(|| format!("unbound static atom {name}"))?;
                let index = if let Some(pos) = args.iter().position(|&x| x == i) {
                    pos
                } else {
                    args.push(i);
                    args.len() - 1
                };
                Pattern::Argument(index)
            }
        })
    }
    fn branch(&self) -> Self {
        Self {
            slots: self.slots.clone(),
            kinds: self.kinds.clone(),
            ..Default::default()
        }
    }
    fn emit(&mut self, action: Action, operands: Vec<usize>) -> Parse<usize> {
        let template_inputs;
        let (inputs, output, cost): (&[Kind], _, _) = match &action {
            Action::Construct(f) => {
                template_inputs = vec![Kind::Type; f.params.len()];
                (&template_inputs, Kind::Type, 1)
            }
            Action::Template(t) => {
                template_inputs = vec![Kind::Str; operands.len()];
                let output = if t.goal { Kind::Goal } else { Kind::Rule };
                (&template_inputs, output, 1)
            }
            Action::Literal(v) => (&[], v.kind(), 1),
            Action::Primitive(op) => {
                let (args, out) = op.signature();
                (args, out, 1)
            }
            Action::Map(f) => (&[Kind::Seq], Kind::Seq, f.cost + 1),
            Action::Call(f) => (&f.inputs, f.output, f.cost),
            Action::Branch(a, b) => {
                if a.output != b.output {
                    return Err("branches have different classifications".into());
                }
                (&[Kind::Bool], a.output, a.cost + b.cost)
            }
        };
        if !operands
            .iter()
            .map(|&i| self.kinds[i])
            .eq(inputs.iter().copied())
        {
            return Err(format!("expected operands {inputs:?}"));
        }
        self.cost += cost;
        if self.cost >= 128 {
            return Err("static expansion limit".into());
        }
        let index = self.kinds.len();
        self.kinds.push(output);
        self.code.push(Instruction { action, operands });
        Ok(index)
    }
}

impl Parser<'_> {
    fn value_kind(&mut self) -> Parse<Kind> {
        Ok(match self.name()?.as_str() {
            "Rule" => Kind::Rule,
            "Goal" => Kind::Goal,
            "Int" => Kind::Int,
            "Bool" => Kind::Bool,
            "Str" => Kind::Str,
            "Type" => Kind::Type,
            "Seq" => {
                self.need("<")?;
                self.need("Type")?;
                self.need(">")?;
                Kind::Seq
            }
            k => return Err(format!("unsupported classification {k}")),
        })
    }
    fn value_body(&mut self, mut b: Builder, block: bool) -> Parse<Arc<Function>> {
        let inputs = b.kinds.clone();
        if block {
            self.need("{")?;
            while self.keyword("my") {
                self.need("$")?;
                let name = self.name()?;
                self.need("=")?;
                let slot = self.expression(&mut b, 0, false)?;
                self.need(";")?;
                if b.slots.insert(name, slot).is_some() {
                    return Err("duplicate static binding".into());
                }
            }
            self.keyword("return");
        }
        let result = self.expression(&mut b, 0, false)?;
        if block {
            self.eat(";");
            self.need("}")?;
        }
        Ok(Arc::new(Function {
            inputs,
            output: b.kinds[result],
            result,
            cost: b.cost + 1,
            code: b.code,
        }))
    }
    fn expression(&mut self, b: &mut Builder, precedence: u8, angle: bool) -> Parse<usize> {
        use Primitive::*;
        if self.depth >= 32 {
            return Err("static nesting limit".into());
        }
        self.depth += 1;
        let mut left = self.atom_value(b)?;
        let ops = [
            ("==", 1, Eq),
            ("!=", 1, Ne),
            ("<=", 1, Le),
            (">=", 1, Ge),
            ("<", 1, Lt),
            (">", 1, Gt),
            ("+", 2, Add),
            ("-", 2, Sub),
            ("*", 3, Mul),
            ("/", 3, Div),
            ("%", 3, Rem),
        ];
        while let Some((_, level, op)) = ops.iter().find(|(token, level, _)| {
            *level >= precedence && !(angle && *token == ">") && self.eat(token)
        }) {
            let right = self.expression(b, level + 1, angle)?;
            left = b.emit(Action::Primitive(*op), vec![left, right])?;
        }
        self.depth -= 1;
        Ok(left)
    }
    fn atom_value(&mut self, b: &mut Builder) -> Parse<usize> {
        self.s = self.s.trim_start();
        if self.eat("-") {
            let v = self.expression(b, 4, false)?;
            return b.emit(Action::Primitive(Primitive::Neg), vec![v]);
        }
        if self.eat("(") {
            let v = self.expression(b, 0, false)?;
            self.need(")")?;
            return Ok(v);
        }
        if self.eat("$") {
            let name = self.name()?;
            return b
                .slots
                .get(&name)
                .copied()
                .ok_or_else(|| format!("unbound static variable ${name}"));
        }
        if self.eat("'") {
            let (s, rest) = self.s.split_once('\'').ok_or("missing quote")?;
            if s.contains('\\') {
                return Err("escaped static string".into());
            }
            self.s = rest;
            return b.emit(Action::Literal(Value::Str(s.to_owned())), vec![]);
        }
        let n = self.s.bytes().take_while(u8::is_ascii_digit).count();
        if n > 0 {
            let i = self.s[..n]
                .parse()
                .map_err(|_| "integer literal overflow")?;
            self.s = &self.s[n..];
            return b.emit(Action::Literal(Value::Int(Some(i))), vec![]);
        }
        let start = self.s;
        let name = self.qualified()?;
        if matches!(name.as_str(), "rule" | "goal") && self.s.trim_start().starts_with('(') {
            let (rule, tail) = literal_rules::prefix(start, name == "goal")?;
            self.s = tail;
            let mut args = Vec::new();
            let rows = rule
                .rows
                .into_iter()
                .map(|row| {
                    row.into_iter()
                        .map(|item| b.pattern(item, &mut args))
                        .collect::<Parse<_>>()
                })
                .collect::<Parse<_>>()?;
            return b.emit(
                Action::Template(Template {
                    goal: rule.goal,
                    label: rule.label.into(),
                    rows,
                }),
                args,
            );
        }
        if name == "if" {
            self.need("(")?;
            let cond = self.expression(b, 0, false)?;
            self.need(")")?;
            let yes = self.value_body(b.branch(), true)?;
            self.need("else")?;
            let no = self.value_body(b.branch(), true)?;
            return b.emit(Action::Branch(yes, no), vec![cond]);
        }
        if name == "intrinsic::map" {
            self.need("(")?;
            let func = self.qualified()?;
            let Some(Term::Function(f)) = lookup(self.names, &func) else {
                return Err("expected static function".into());
            };
            if f.inputs != [Kind::Type] || f.output != Kind::Type {
                return Err("expected Type -> Type".into());
            }
            self.need(",")?;
            let seq = self.expression(b, 0, false)?;
            self.need(")")?;
            return b.emit(Action::Map(f.clone()), vec![seq]);
        }
        let action = match lookup(self.names, &name) {
            Some(Term::Function(f)) => Action::Call(f.clone()),
            Some(Term::Constant(value)) => return b.emit(Action::Literal(value.clone()), vec![]),
            _ => {
                if let Some(op) = name.strip_prefix("intrinsic::").and_then(Primitive::parse) {
                    Action::Primitive(op)
                } else if self.s.trim_start().starts_with(['(', '<'])
                    && let Some(f) = functions::static_constructor(&name, self.names)
                {
                    Action::Construct(Arc::new(f))
                } else {
                    self.s = start;
                    let ty = self.contract()?;
                    if !self.obligations.is_empty() {
                        return Err("unresolved static operand constraints".into());
                    }
                    return b.emit(Action::Literal(Value::Type(ty)), vec![]);
                }
            }
        };
        let close = self.arguments()?;
        let mut args = vec![];
        if !self.eat(close) {
            loop {
                args.push(self.expression(b, 0, close == ">")?);
                if self.eat(close) {
                    break;
                }
                self.need(",")?;
            }
        }
        b.emit(action, args)
    }
}

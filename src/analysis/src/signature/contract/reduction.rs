//! Elaborate typed static terms. Both branches are checked here.
//! Reduction itself is independent of the source language and the workspace.
use super::*;
use crate::syntax::literal_rules::{self, Literal};
use crate::types::reduction::{
    Action, Function, Instruction, Kind, Pattern, Primitive, Template, Value,
};
use std::{collections::BTreeMap, sync::Arc};

pub(crate) fn classification(text: &str) -> Option<Kind> {
    let names = Names::new();
    let mut parser = Parser::new(text, &names);
    let kind = parser.value_kind().ok()?;
    parser.end().ok()?;
    Some(kind)
}

pub(crate) fn reduction(
    name: &str,
    header: &str,
    rhs: &str,
    names: &Names,
    block: bool,
    outer: &[String],
) -> Parse<Ty> {
    let mut p = parser(header, names, outer);
    let function = p.s.trim_start().starts_with(['(', '<']);
    let f = p.abstraction_value(Builder::default(), Some(rhs), block)?;
    p.end()?;
    let term = if function {
        Term::Constant(Value::Function(f))
    } else {
        match f.run(vec![])? {
            Value::Type(t) => return Ok(t),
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
    Ok(Static(Box::new(term)))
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
                    .get(&format!("${name}"))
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
        let (inputs, output, cost) = match &action {
            Action::Template(t) => {
                let output = if t.goal { Kind::Goal } else { Kind::Rule };
                (vec![Kind::Str; operands.len()], output, 1)
            }
            Action::Literal(v) => (vec![], v.kind(), 1),
            Action::Primitive(op) => {
                let (args, out) = op.signature();
                (args, out, 1)
            }
            Action::Close(f) => (self.kinds.clone(), f.kind(), f.cost),
            Action::Product => {
                let items: Vec<_> = operands.iter().map(|&i| self.kinds[i].clone()).collect();
                (items.clone(), Kind::Product(items), 1)
            }
            Action::Project(i) => {
                let input = &self.kinds[operands[0]];
                let Kind::Product(items) = input else {
                    return Err("expected product".into());
                };
                (vec![input.clone()], items[*i].clone(), 1)
            }
            Action::Apply => {
                let Kind::Arrow(sig) = &self.kinds[operands[0]] else {
                    return Err("expected a static function".into());
                };
                let mut inputs = vec![Kind::Arrow(sig.clone())];
                inputs.extend(sig.inputs.iter().cloned());
                (inputs, sig.output.clone(), 1)
            }
            Action::Branch(a, b) => {
                if a.output != b.output {
                    return Err("branches have different classifications".into());
                }
                (vec![Kind::Bool], a.output.clone(), a.cost + b.cost)
            }
        };
        if !operands.iter().map(|&i| &self.kinds[i]).eq(inputs.iter()) {
            return Err(format!("expected operands {inputs:?}"));
        }
        output.check_size()?;
        self.cost += cost;
        if self.cost >= 128 {
            return Err("static expansion limit".into());
        }
        let index = self.kinds.len();
        self.kinds.push(output);
        self.code.push(Instruction { action, operands });
        Ok(index)
    }
    fn finish(self, captured: usize, result: usize) -> Arc<Function> {
        let inputs = self.kinds[captured..self.kinds.len() - self.code.len()].to_vec();
        Function::program(
            inputs,
            self.kinds[result].clone(),
            self.code,
            result,
            self.cost + 1,
        )
    }
}

impl<'a> Parser<'a> {
    pub(super) fn computed_value(&mut self) -> Parse<Value> {
        let mut b = Builder::default();
        let result = self.expression(&mut b, 0, true)?;
        b.finish(0, result).run(vec![])
    }

    fn value_kind(&mut self) -> Parse<Kind> {
        if self.depth >= 32 {
            return Err("classification nesting limit".into());
        }
        self.depth += 1;
        let mut inputs = vec![];
        if self.eat("(") {
            if !self.eat(")") {
                loop {
                    inputs.push(self.value_kind()?);
                    if self.eat(")") {
                        break;
                    }
                    self.need(",")?;
                }
            }
        } else {
            inputs.push(match self.name()?.as_str() {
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
            });
        }
        let kind = if self.eat("->") {
            Kind::arrow(inputs, self.value_kind()?)
        } else if inputs.len() == 1 {
            inputs.remove(0)
        } else if inputs.len() > 1 {
            Kind::Product(inputs)
        } else {
            return Err("expected -> after input classifications".into());
        };
        self.depth -= 1;
        Ok(kind)
    }

    // One group creates one closure. A nested group captures the preceding
    // registers, exactly as an explicit anonymous definition would.
    fn abstraction_value(
        &mut self,
        mut b: Builder,
        rhs: Option<&'a str>,
        block: bool,
    ) -> Parse<Arc<Function>> {
        if self.depth >= 32 {
            return Err("static nesting limit".into());
        }
        self.depth += 1;
        let captured = b.kinds.len();
        if self.s.trim_start().starts_with(['(', '<']) {
            let close = self.arguments()?;
            if close != ")" || !self.eat(close) {
                loop {
                    let sigil = self.eat("$");
                    let mut name = self.name()?;
                    if sigil {
                        name.insert(0, '$')
                    }
                    self.need(":")?;
                    let kind = self.value_kind()?;
                    if b.slots
                        .insert(name, b.kinds.len())
                        .is_some_and(|i| i >= captured)
                        || b.kinds.len() - captured >= 16
                    {
                        return Err("invalid or duplicate static parameter".into());
                    }
                    b.kinds.push(kind);
                    if self.eat(close) {
                        break;
                    }
                    self.need(",")?;
                    if self.eat(close) {
                        break;
                    }
                }
            }
        } else if rhs.is_none() {
            return Err("expected static parameters".into());
        }
        let result = if self.s.trim_start().starts_with(['(', '<']) {
            let nested = self.abstraction_value(b.branch(), rhs, block)?;
            b.emit(Action::Close(nested), (0..b.kinds.len()).collect())?
        } else {
            let expected = self.eat(":").then(|| self.value_kind()).transpose()?;
            if let Some(rhs) = rhs {
                self.end()?;
                self.s = rhs;
            }
            let result = self.value_body(&mut b, block)?;
            if expected.is_some_and(|k| k != b.kinds[result]) {
                return Err("wrong static result classification".into());
            }
            result
        };
        self.depth -= 1;
        Ok(b.finish(captured, result))
    }

    fn branch_body(&mut self, mut b: Builder) -> Parse<Arc<Function>> {
        let result = self.value_body(&mut b, true)?;
        Ok(b.finish(0, result))
    }

    fn value_body(&mut self, b: &mut Builder, block: bool) -> Parse<usize> {
        if block {
            self.need("{")?;
            while self.keyword("my") {
                let unpack = self.eat("(");
                let mut names = vec![];
                loop {
                    self.need("$")?;
                    names.push(format!("${}", self.name()?));
                    if !unpack || self.eat(")") {
                        break;
                    }
                    self.need(",")?;
                }
                self.need("=")?;
                let slot = self.expression(b, 0, false)?;
                self.need(";")?;
                if unpack
                    && !matches!(&b.kinds[slot], Kind::Product(items) if names.len() == items.len())
                {
                    return Err("wrong product arity".into());
                }
                for (i, name) in names.into_iter().enumerate() {
                    let value = if unpack {
                        b.emit(Action::Project(i), vec![slot])?
                    } else {
                        slot
                    };
                    if b.slots.insert(name, value).is_some() {
                        return Err("duplicate static binding".into());
                    }
                }
            }
            self.keyword("return");
        }
        let result = self.expression(b, 0, false)?;
        if block {
            self.eat(";");
            self.need("}")?;
        }
        Ok(result)
    }
    fn expression(&mut self, b: &mut Builder, precedence: u8, angle: bool) -> Parse<usize> {
        use Primitive::*;
        if self.depth >= 32 {
            return Err("static nesting limit".into());
        }
        self.depth += 1;
        let mut left = self.atom_value(b)?;
        while self.eat("->")
            || self.s.trim_start().starts_with('(')
            || matches!(b.kinds[left], Kind::Arrow(_)) && self.s.trim_start().starts_with('<')
        {
            let mut args = vec![left];
            args.extend(self.value_args(b)?);
            left = b.emit(Action::Apply, args)?;
        }
        let ops = [
            ("|", 0, Join),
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
            if self.eat(")") {
                return Ok(v);
            }
            let mut items = vec![v];
            loop {
                self.need(",")?;
                items.push(self.expression(b, 0, false)?);
                if self.eat(")") {
                    break;
                }
            }
            return b.emit(Action::Product, items);
        }
        if self.eat("$") {
            let name = format!("${}", self.name()?);
            return b
                .slots
                .get(&name)
                .copied()
                .ok_or_else(|| format!("unbound static variable {name}"));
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
            let yes = self.branch_body(b.branch())?;
            self.need("else")?;
            let no = self.branch_body(b.branch())?;
            return b.emit(Action::Branch(yes, no), vec![cond]);
        }
        if name == "def" {
            if let Some(f) = self.structural_lambda()? {
                return b.emit(Action::Literal(Value::Function(f)), vec![]);
            }
            let f = self.abstraction_value(b.branch(), None, true)?;
            return b.emit(Action::Close(f), (0..b.kinds.len()).collect());
        }
        if let Some(&slot) = b.slots.get(&name) {
            return Ok(slot);
        }
        if let Some(op) = name.strip_prefix("intrinsic::").and_then(Primitive::parse) {
            let args = self.value_args(b)?;
            return b.emit(Action::Primitive(op), args);
        }
        if let Some(value) = self.names.get(&name).and_then(|d| d.body.as_constant()) {
            return b.emit(Action::Literal(value.clone()), vec![]);
        }
        if let Some(f) = functions::static_constructor(&name, self.names) {
            return b.emit(Action::Literal(Value::Function(f)), vec![]);
        }
        self.s = start;
        let ty = self.contract()?;
        if !self.obligations.is_empty() {
            return Err("unresolved static operand constraints".into());
        }
        b.emit(Action::Literal(Value::Type(ty)), vec![])
    }

    fn value_args(&mut self, b: &mut Builder) -> Parse<Vec<usize>> {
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
        Ok(args)
    }
}

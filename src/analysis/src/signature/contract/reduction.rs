//! Elaborate typed static terms. Both branches are checked here.
//! Reduction itself is independent of the source language and the workspace.
use super::*;
use crate::syntax::literal_rules::{self, Literal};
use crate::types::reduction::{
    Action, Function, Kind, Pattern, Primitive, Program, Template, Value,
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
    let f = p.abstraction_value(Scope::default(), Some(rhs), block)?;
    p.end()?;
    if function {
        return Ok(Ty::constant(Value::Function(f)));
    }
    let mut value = f.run(vec![])?;
    match &mut value {
        Value::Rule(c) => {
            if c.name.is_empty() {
                c.name = name.into();
            }
            c.validate()?;
        }
        Value::Int(None) => return Err("integer overflow or undefined operation".into()),
        _ => (),
    }
    Ok(match value {
        Value::Type(t) => t,
        Value::Effect(e) => EffectSet(e),
        v => Ty::constant(v),
    })
}

#[derive(Default)]
struct Scope {
    effect_labels: bool,
    slots: BTreeMap<String, usize>,
    program: Program,
}
impl Scope {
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
            effect_labels: self.effect_labels,
            program: self.program.nested(),
        }
    }
}

impl<'a> Parser<'a> {
    pub(super) fn effect_union(&mut self) -> Parse<Effects> {
        match self.reduce_expression(true)? {
            Value::Effect(e) => Ok(e),
            _ => Err("expected an effect".into()),
        }
    }
    pub(super) fn computed_value(&mut self) -> Parse<Value> {
        // A symbolic parameter is not a negative answer to a type test.
        // Elaborate the call as an application in the enclosing function.
        if self.abstracting {
            return Err("application requires a static argument".into());
        }
        self.reduce_expression(false)
    }
    fn reduce_expression(&mut self, effect_labels: bool) -> Parse<Value> {
        let mut b = Scope {
            effect_labels,
            ..Scope::default()
        };
        let result = self.expression(&mut b, 0, true)?;
        b.program.finish(0, result)?.run(vec![])
    }

    pub(super) fn value_kind(&mut self) -> Parse<Kind> {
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
                "Effect" => Kind::Effect,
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
        mut b: Scope,
        rhs: Option<&'a str>,
        block: bool,
    ) -> Parse<Arc<Function>> {
        if self.depth >= 32 {
            return Err("static nesting limit".into());
        }
        self.depth += 1;
        let captured = b.program.registers().len();
        if self.s.trim_start().starts_with(['(', '<']) {
            for (name, kind) in self.parameter_group()? {
                if b.slots
                    .insert(name, b.program.registers().len())
                    .is_some_and(|i| i >= captured)
                    || b.program.registers().len() - captured >= 16
                {
                    return Err("invalid or duplicate static parameter".into());
                }
                b.effect_labels |= kind == Kind::Effect;
                b.program.parameter(kind)?;
            }
        } else if rhs.is_none() {
            return Err("expected static parameters".into());
        }
        let result = if self.s.trim_start().starts_with(['(', '<']) {
            let nested = self.abstraction_value(b.branch(), rhs, block)?;
            b.program.close(nested)?
        } else {
            let expected = self.eat(":").then(|| self.value_kind()).transpose()?;
            if let Some(rhs) = rhs {
                self.end()?;
                self.s = rhs;
            }
            b.effect_labels |= expected == Some(Kind::Effect);
            let result = self.value_body(&mut b, block)?;
            if expected.is_some_and(|k| k != b.program.registers()[result]) {
                return Err("wrong static result classification".into());
            }
            result
        };
        self.depth -= 1;
        b.program.finish(captured, result)
    }

    fn branch_body(&mut self, mut b: Scope) -> Parse<Arc<Function>> {
        let result = self.value_body(&mut b, true)?;
        b.program.finish(0, result)
    }

    fn value_body(&mut self, b: &mut Scope, block: bool) -> Parse<usize> {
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
                    && !matches!(&b.program.registers()[slot], Kind::Product(items) if names.len() == items.len())
                {
                    return Err("wrong product arity".into());
                }
                for (i, name) in names.into_iter().enumerate() {
                    let value = if unpack {
                        b.program.emit(Action::Project(i), vec![slot])?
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
    fn expression(&mut self, b: &mut Scope, precedence: u8, angle: bool) -> Parse<usize> {
        use Primitive::*;
        if self.depth >= 32 {
            return Err("static nesting limit".into());
        }
        self.depth += 1;
        let mut left = self.atom_value(b)?;
        while self.eat("->")
            || self.s.trim_start().starts_with('(')
            || matches!(b.program.registers()[left], Kind::Arrow(_))
                && self.s.trim_start().starts_with('<')
        {
            let Kind::Arrow(sig) = b.program.registers()[left].clone() else {
                return Err("expected a static function".into());
            };
            let mut args = vec![left];
            args.extend(self.value_args(b, &sig.inputs)?);
            left = b.program.emit(Action::Apply, args)?;
        }
        let ops = [
            ("|", 0, Join),
            ("&", 2, EffectCommon),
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
            let op = match (&b.program.registers()[left], *op) {
                (Kind::Effect, Join) => EffectUnion,
                (Kind::Effect, Sub) => EffectWithout,
                (_, op) => op,
            };
            left = b.program.emit(Action::Primitive(op), vec![left, right])?;
        }
        self.depth -= 1;
        Ok(left)
    }
    // Use the ordinary substitution instruction for dynamic components.
    // Internal slot names cannot collide with source identifiers.
    fn aggregate_value(&mut self, b: &mut Scope, name: &str) -> Parse<usize> {
        let mut operands = vec![];
        let mut params = vec![];
        let body = self.aggregate_type(name, |p, angle| {
            let slot = p.expression(b, 0, angle)?;
            let key = format!("#{}", params.len());
            operands.push(slot);
            params.push(key.clone());
            Ok(Var(key))
        })?;
        if params.is_empty() {
            return b.program.emit(Action::Literal(Value::Type(body)), vec![]);
        }
        let mut def = Definition::new(params, body, vec![]);
        def.captures = self.vars.clone();
        b.program.emit(Action::Instantiate(Arc::new(def)), operands)
    }

    fn atom_value(&mut self, b: &mut Scope) -> Parse<usize> {
        self.s = self.s.trim_start();
        if self.eat("+") {
            return self.aggregate_value(b, "+");
        }
        if self.eat("-") {
            let v = self.expression(b, 4, false)?;
            return b.program.emit(Action::Primitive(Primitive::Neg), vec![v]);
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
            return b.program.emit(Action::Product, items);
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
            return b
                .program
                .emit(Action::Literal(Value::Str(s.to_owned())), vec![]);
        }
        let n = self.s.bytes().take_while(u8::is_ascii_digit).count();
        if n > 0 {
            let i = self.s[..n]
                .parse()
                .map_err(|_| "integer literal overflow")?;
            self.s = &self.s[n..];
            return b.program.emit(Action::Literal(Value::Int(Some(i))), vec![]);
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
            return b.program.emit(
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
            return b.program.emit(Action::Branch(yes, no), vec![cond]);
        }
        if name == "def" {
            if let Some(f) = self.structural_lambda()? {
                return b.program.emit(Action::Literal(Value::Function(f)), vec![]);
            }
            let f = self.abstraction_value(b.branch(), None, true)?;
            return b.program.close(f);
        }
        if let Some(&slot) = b.slots.get(&name) {
            return Ok(slot);
        }
        if let Some(op) = name.strip_prefix("intrinsic::").and_then(Primitive::parse) {
            let args = self.value_args(b, &op.signature().0)?;
            return b.program.emit(Action::Primitive(op), args);
        }
        if let Some(value) = self.names.get(&name).and_then(|d| d.body.as_constant()) {
            return b.program.emit(Action::Literal(value.clone()), vec![]);
        }
        if let Some(f) = functions::static_constructor(&name, self.names) {
            return b.program.emit(Action::Literal(Value::Function(f)), vec![]);
        }
        if functions::aggregate(&name) {
            return self.aggregate_value(b, &name);
        }
        if let Some(row) = self.effect_atom(&name, b.effect_labels) {
            return b.program.emit(Action::Literal(Value::Effect(row)), vec![]);
        }
        self.s = start;
        let ty = self.contract()?;
        if !self.obligations.is_empty() {
            return Err("unresolved static operand constraints".into());
        }
        b.program.emit(Action::Literal(Value::Type(ty)), vec![])
    }

    fn value_args(&mut self, b: &mut Scope, expected: &[Kind]) -> Parse<Vec<usize>> {
        let close = self.arguments()?;
        let mut args = vec![];
        if !self.eat(close) {
            loop {
                let labels = b.effect_labels;
                b.effect_labels |= expected.get(args.len()) == Some(&Kind::Effect);
                args.push(self.expression(b, 0, close == ">")?);
                b.effect_labels = labels;
                if self.eat(close) {
                    break;
                }
                self.need(",")?;
            }
        }
        Ok(args)
    }
}

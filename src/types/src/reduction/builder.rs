//! Typed registers for static applications. The source elaborator supplies
//! lexical slots. Only this builder publishes checked instruction bodies.
use super::*;

#[derive(Default)]
pub struct Program {
    kinds: Vec<Kind>,
    code: Vec<Instruction>,
    cost: usize,
}

// Structural definitions retain their symbolic body for inversion and proof
// obligations. Only unconstrained abstractions can become ordinary values.
fn parameters(def: &crate::Definition) -> Result<Vec<Kind>> {
    if !def.requires.is_empty()
        || def.group_ends.last() != Some(&def.params.len())
        || !def.group_ends.is_sorted()
        || def.group_ends.len() > 32
        || def.params.iter().any(|p| p.starts_with(['!', '.', '?']))
        || matches!(def.body, Ty::Static(_) | Ty::EffectSet(_))
    {
        return Err("expected an unconstrained type function".into());
    }
    Ok(def
        .params
        .iter()
        .map(|name| {
            let arity = name.bytes().take_while(|b| *b == b'^').count();
            if arity == 0 {
                Kind::Type
            } else {
                Kind::arrow(vec![Kind::Type; arity], Kind::Type)
            }
        })
        .collect())
}

impl Program {
    pub(super) fn structural(def: crate::Definition) -> Result<Arc<Function>> {
        let kinds = parameters(&def)?;
        let mut ends = def.group_ends.clone();
        ends.pop();
        let mut program = Self::default();
        for kind in kinds {
            program.parameter(kind)?;
        }
        let operands = (0..program.kinds.len()).collect();
        let result = program.emit(Action::Instantiate(Arc::new(def)), operands)?;
        let captured = ends.last().copied().unwrap_or(0);
        let mut function = program.finish(captured, result)?;
        // Each parent closes over precisely the prefix of its child's slots.
        while ends.pop().is_some() {
            let mut parent = Self {
                kinds: function.body.environment.clone(),
                ..Self::default()
            };
            let result = parent.close(function)?;
            function = parent.finish(ends.last().copied().unwrap_or(0), result)?;
        }
        Ok(function)
    }

    pub fn registers(&self) -> &[Kind] {
        &self.kinds
    }

    pub fn parameter(&mut self, kind: Kind) -> Result<()> {
        if !self.code.is_empty() {
            return Err("parameter after instruction".into());
        }
        kind.check_size()?;
        self.kinds.push(kind);
        Ok(())
    }

    pub fn nested(&self) -> Self {
        Self {
            kinds: self.kinds.clone(),
            ..Self::default()
        }
    }

    pub fn close(&mut self, function: Arc<Function>) -> Result<usize> {
        self.emit(Action::Close(function), (0..self.kinds.len()).collect())
    }

    pub fn emit(&mut self, action: Action, operands: Vec<usize>) -> Result<usize> {
        if operands.iter().any(|i| *i >= self.kinds.len()) {
            return Err("invalid static operand".into());
        }
        let first = || {
            operands
                .first()
                .map(|&i| &self.kinds[i])
                .ok_or("missing static operand")
        };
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
            Action::Instantiate(def) => (parameters(def)?, Kind::Type, 1),
            Action::Close(f) => (f.body.environment.clone(), f.kind(), f.cost),
            Action::Product => {
                let items: Vec<_> = operands.iter().map(|&i| self.kinds[i].clone()).collect();
                (items.clone(), Kind::Product(items), 1)
            }
            Action::Project(i) => {
                let input = first()?;
                let Kind::Product(items) = input else {
                    return Err("expected product".into());
                };
                (
                    vec![input.clone()],
                    items.get(*i).ok_or("invalid product index")?.clone(),
                    1,
                )
            }
            Action::Apply => {
                let Kind::Arrow(sig) = first()? else {
                    return Err("expected a static function".into());
                };
                let mut inputs = vec![Kind::Arrow(sig.clone())];
                inputs.extend(sig.inputs.iter().cloned());
                (inputs, sig.output.clone(), 1)
            }
            Action::Branch(a, b) => {
                if a.inputs != self.kinds || b.inputs != self.kinds {
                    return Err("branch environment mismatch".into());
                }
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
    pub fn finish(self, captured: usize, result: usize) -> Result<Arc<Function>> {
        let inputs = self
            .kinds
            .get(captured..self.kinds.len() - self.code.len())
            .ok_or("invalid static environment")?
            .to_vec();
        let output = self
            .kinds
            .get(result)
            .ok_or("invalid static result")?
            .clone();
        let function = Arc::new(Function {
            signature: Arc::new(Signature { inputs, output }),
            body: Arc::new(Body {
                code: self.code,
                result,
                environment: self.kinds[..captured].to_vec(),
            }),
            captures: vec![],
            cost: self.cost + 1,
        });
        function.kind().check_size()?;
        Ok(function)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_programs_are_rejected_before_reduction() {
        let mut p = Program::default();
        assert!(p.emit(Action::Apply, vec![]).is_err());
        assert!(p.emit(Action::Project(1), vec![8]).is_err());
        p.parameter(Kind::Int).unwrap();
        let f = p.nested().finish(1, 0).unwrap();
        assert!(f.run(vec![]).is_err());
        let mut wrong = Program::default();
        wrong.parameter(Kind::Str).unwrap();
        assert!(wrong.close(f.clone()).is_err());
        let closed = p.close(f).unwrap();
        assert!(p.parameter(Kind::Int).is_err());
        let call = p.emit(Action::Apply, vec![closed]).unwrap();
        let program = p.finish(0, call).unwrap();
        assert_eq!(
            program.run(vec![Value::Int(Some(42))]).unwrap(),
            Value::Int(Some(42))
        );
    }
}

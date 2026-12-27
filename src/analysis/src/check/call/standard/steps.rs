//! Execute the checked premises against a single invocation. The only steps
//! reading new arguments are the ordered numeric prefix and list tail of a
//! mutable array operation. All projections consume previously read values.
use super::*;
use crate::types::reduction::Value;
use crate::{
    extension::literal,
    stdlib::{Condition, Projection, Step},
};

pub(super) struct Frame {
    pub first: Option<Ty>,
    pub key: Ty,
    pub value: Ty,
    pub bindings: Bindings,
    pub list: Option<Ty>,
    pub reuse: bool,
    pub destination: Option<flow::Destination>,
    pub current: Option<Ty>,
}
impl Default for Frame {
    fn default() -> Self {
        Self {
            first: None,
            key: Unknown,
            value: Unknown,
            bindings: Bindings::new(),
            list: None,
            reuse: false,
            destination: None,
            current: None,
        }
    }
}

impl Check<'_> {
    fn transform(&mut self, site: Expr<'_>, op: &crate::types::reduction::Function, seq: Ty) -> Ty {
        op.run(vec![Value::Seq(seq)])
            .and_then(Value::ty)
            .unwrap_or_else(|reason| {
                self.out.emit(site.span(), "Unchecked", reason);
                Unknown
            })
    }

    pub(super) fn apply_steps(
        &mut self,
        site: Expr<'_>,
        args: &[Expr<'_>],
        spec: &Builtin,
        mut result: Ty,
        mut frame: Frame,
    ) -> Option<Ty> {
        let name = spec.name;
        let mut measured = (None, 0);
        let mut head = None;
        let mut hit = false;
        let mut values = vec![];
        for step in &spec.plan.steps {
            match *step {
                Step::Number(i, default) => {
                    if let Some(&arg) = args.get(i) {
                        let actual = self.scalar(arg);
                        if actual == Never {
                            return None;
                        }
                        if !self.numeric_text(arg) {
                            self.expect(arg, &Num, &actual, &format!("{name} argument {}", i + 1));
                        }
                        values.push(Value::Int(aggregate::decimal_offset(arg.text())));
                    } else {
                        values.push(Value::Int(Some(default)));
                    }
                }
                Step::Rest(i) => {
                    let added = self.sequence(args.get(i..).unwrap_or_default().to_vec());
                    if added == Never {
                        return None;
                    }
                    match frame.destination.as_ref().and_then(|d| d.bound.clone()) {
                        Some(Tuple(_) | TupleRef(_)) => {
                            self.out.emit(
                                site.span(),
                                "TypeMismatch",
                                "cannot resize a fixed tuple",
                            );
                            return Some(Unknown);
                        }
                        Some(Array(t)) => self.check_arg(
                            site,
                            &t,
                            &crate::types::reduction::elements(added.clone()),
                            &format!("{name} replacement"),
                        ),
                        _ => {}
                    }
                    let fresh = frame
                        .destination
                        .as_ref()
                        .and_then(|d| d.current(&self.env))
                        .filter(|t| {
                            !crate::ir::is_arguments(args[0]) && matches!(t, Tuple(_) | Array(_))
                        });
                    let Some(seq @ (Tuple(_) | Array(_))) = fresh.or(frame.current.take()) else {
                        if let Some(dest) = frame.destination.take() {
                            self.commit_array(dest, Unknown);
                        } else {
                            self.escaped(aggregate_base(args[0]), false);
                        }
                        self.out.emit(
                            site.span(),
                            "Unchecked",
                            format!("cannot establish {name} target"),
                        );
                        return Some(Unknown);
                    };
                    values.push(Value::Seq(seq));
                    values.push(Value::Seq(added));
                }
                Step::Compute(ref op, ref slots) => {
                    let input = slots.iter().map(|&i| values[i].clone()).collect();
                    match op.run(input) {
                        Ok(value) => values.push(value),
                        Err(reason) => {
                            if let Some(dest) = frame.destination.take() {
                                self.commit_array(dest, Unknown);
                            } else {
                                self.escaped(aggregate_base(args[0]), false);
                            }
                            self.out.emit(site.span(), "Unchecked", reason);
                            return Some(Unknown);
                        }
                    }
                }
                Step::Store(i) => {
                    if let Some(dest) = frame.destination.take() {
                        self.commit_array(dest, values[i].clone().ty().expect("checked store"));
                    } else {
                        self.escaped(aggregate_base(args[0]), false);
                        self.out.emit(
                            args[0].span(),
                            "Unchecked",
                            format!("cannot track {name} destination"),
                        );
                    }
                }
                Step::Yield(i) => {
                    let list = values[i].clone().ty().expect("checked result");
                    if list.uncertain() {
                        self.out.emit(
                            site.span(),
                            "Unchecked",
                            format!("{name} has unknown element types"),
                        );
                    }
                    frame.list = Some(list);
                }
                Step::Bytes(i) => {
                    if let Some(&input) = args.get(i) {
                        measured = (
                            literal(input).filter(|s| s.is_ascii()).map(str::len),
                            self.minimum_bytes(input),
                        );
                    }
                }
                Step::Scan(ref alphabet, i) => {
                    let Some((first, list)) = literal(args[i])
                        .and_then(|fmt| template::fields(alphabet, fmt, measured.0, measured.1))
                    else {
                        self.unknown_effect();
                        self.out.emit(
                            site.span(),
                            "Unchecked",
                            format!("{name} depends on a dynamic or unsupported layout"),
                        );
                        return Some(builtins::contexts(Unknown, Unknown.array()));
                    };
                    head = Some(first);
                    frame.list = Some(list);
                }
                Step::Context(ref which) => {
                    let list = frame.list.take().expect("validated list");
                    let scalar = match which {
                        Projection::Measured => head.take().expect("checked layout projection"),
                        Projection::Computed(op) => self.transform(site, op, list.clone()),
                        Projection::Declared => lists::scalar_projection(result),
                    };
                    result = builtins::contexts(scalar, list);
                }
                Step::Singleton => {
                    if let Context(s, l) = &result
                        && matches!(&**l,Tuple(ts) if ts.len()==1 && ts[0]==**s && !matches!(**s,Union(_)|Undef))
                    {
                        result = *s.clone();
                    }
                }
                Step::Transform(ref op) => {
                    frame.list =
                        Some(self.transform(site, op, frame.list.take().expect("checked list")));
                    head = None;
                }
                Step::Bind(var, key) => {
                    frame.bindings.insert(
                        var.into(),
                        if key {
                            frame.key.clone()
                        } else {
                            frame.value.clone()
                        },
                    );
                }
                Step::PreserveRecords => {
                    if matches!(frame.value, Record(_))
                        && self.contracted_container(aggregate_base(args[0]))
                    {
                        self.body.values.record_results.insert(site.id());
                    }
                }
                Step::OnPair => {
                    self.body
                        .tests
                        .each_value_defined
                        .insert(site.span().start, frame.value.definitely_defined());
                }
                Step::TransformList(condition, ref op) => {
                    let applies = match condition {
                        Condition::Empty => args.is_empty(),
                        Condition::UnlessLocal => {
                            !args.is_empty()
                                || !(self.body.params.open
                                    || self.env.contains_key(&Binding::Named("@_".into())))
                        }
                    };
                    if applies && let Context(_, list) = &mut result {
                        **list = self.transform(site, op, *list.clone());
                    }
                }
                Step::TextPath => {
                    if let Some(ty) = &frame.first {
                        self.text_operand(args[0], ty, index::TextUse::FileTest);
                    }
                }
                Step::Cache(key, ref want) => {
                    hit = frame.reuse && self.body.flow.facts.cache == Some(key);
                    if frame.reuse || frame.first.as_ref() == Some(want) {
                        self.body.tests.cache_tests.insert(site.id(), key);
                    }
                }
                Step::DefinedOnHit => {
                    if hit {
                        result = result.defined();
                    }
                }
                Step::SuccessFields(ref op) => {
                    if let Context(_, list) = &result {
                        let projected = self.transform(site, op, *list.clone());
                        self.body.tests.success_lists.insert(site.id(), projected);
                    }
                }
                Step::SuccessOnHit => {
                    if hit && let Context(_, list) = &mut result {
                        **list = self.body.tests.success_lists[&site.id()].clone();
                    }
                }
                Step::Bound(src, start, size) => {
                    if args.len() == size + 1
                        && let Some(&source) = args.get(src)
                        && let Some(start) = args
                            .get(start)
                            .and_then(|v| aggregate::decimal_offset(v.text()))
                        && let Some(size) = args
                            .get(size)
                            .and_then(|v| aggregate::decimal_offset(v.text()))
                        && start >= 0
                        && size >= 0
                    {
                        let n = self
                            .minimum_bytes(source)
                            .saturating_sub(start as usize)
                            .min(size as usize);
                        self.body.tests.byte_bounds.insert(site.id(), n);
                    }
                }
                Step::PropagateUndef => {
                    let v = frame
                        .first
                        .clone()
                        .unwrap_or_else(|| self.incoming(&Binding::Named("$_".into())));
                    if v == Undef {
                        result = Undef;
                    } else if v.definitely_defined() {
                        result = result.defined();
                    }
                }
                Step::DefinedAtZero(i) => {
                    if args.get(i).is_some_and(|v| v.text() == "0") {
                        result = result.defined();
                    }
                }
                Step::Write(arity, i, ref row) => {
                    if args.len() == arity {
                        self.escaped(args[i], true);
                        self.observe(site, name, row);
                    }
                }
            }
        }
        if matches!(spec.plan.eval, Eval::Sentinel(_)) && !hit {
            self.body.flow.facts.cache = None;
        }
        Some(if spec.sig.vars.is_empty() {
            result
        } else {
            result.subst(&frame.bindings)
        })
    }
}

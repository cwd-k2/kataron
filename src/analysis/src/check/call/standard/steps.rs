//! Execute the checked premises against a single invocation. The only steps
//! reading new arguments are the ordered numeric prefix and list tail of a
//! mutable array operation. All projections consume previously read values.
use super::*;
use crate::{
    extension::literal,
    stdlib::{Projection, Step},
};

pub(super) struct Frame {
    pub first: Option<Ty>,
    pub key: Ty,
    pub value: Ty,
    pub bindings: Bindings,
    pub list: Option<Ty>,
    pub reuse: bool,
    pub edit: sequence::Edit,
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
            edit: sequence::Edit::default(),
        }
    }
}

fn endpoint(list: &Ty, last: bool) -> Ty {
    match list {
        Tuple(items) => if last { items.last() } else { items.first() }
            .cloned()
            .unwrap_or(Undef),
        Array(t) => t.clone().nullable(),
        _ => Unknown,
    }
}

impl Check<'_> {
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
        for step in &spec.plan.steps {
            match *step {
                Step::Number(i) => {
                    if let Some(&arg) = args.get(i) {
                        let actual = self.scalar(arg);
                        if actual == Never {
                            return None;
                        }
                        if !self.numeric_text(arg) {
                            self.expect(arg, &Num, &actual, &format!("{name} argument {}", i + 1));
                        }
                    }
                }
                Step::Rest(i) => {
                    let added = self.sequence(args.get(i..).unwrap_or_default().to_vec());
                    if added == Never {
                        return None;
                    }
                    match frame
                        .edit
                        .destination
                        .as_ref()
                        .and_then(|d| d.bound.clone())
                    {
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
                            &sequence::elements(added.clone()),
                            &format!("{name} replacement"),
                        ),
                        _ => {}
                    }
                    frame.edit.replacement = Some(added);
                }
                Step::Cut(start, len) => {
                    if !crate::ir::is_arguments(args[0])
                        && let Some(current) = frame
                            .edit
                            .destination
                            .as_ref()
                            .and_then(|d| d.current(&self.env))
                        && matches!(current, Tuple(_) | Array(_))
                    {
                        frame.edit.current = Some(current);
                    }
                    frame.list = frame
                        .edit
                        .cut(args.get(start).copied(), args.get(len).copied());
                    if frame.list.is_none() {
                        if let Some(dest) = frame.edit.destination.take() {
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
                    }
                    if frame.list.as_ref().is_some_and(Ty::uncertain) {
                        self.out.emit(
                            site.span(),
                            "Unchecked",
                            format!("{name} has unknown element types"),
                        );
                    }
                }
                Step::Fill => frame.edit.fill(),
                Step::Store => {
                    if let Some(dest) = frame.edit.destination.take() {
                        self.commit_array(
                            dest,
                            frame.edit.current.take().expect("validated storage"),
                        );
                    } else {
                        self.escaped(aggregate_base(args[0]), false);
                        self.out.emit(
                            args[0].span(),
                            "Unchecked",
                            format!("cannot track {name} destination"),
                        );
                    }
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
                Step::Context(which) => {
                    let list = frame.list.take().expect("validated list");
                    let scalar = match which {
                        Projection::First => head.take().unwrap_or_else(|| endpoint(&list, false)),
                        Projection::Last => endpoint(&list, true),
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
                Step::Reverse => {
                    if let Some(Tuple(xs)) = &mut frame.list {
                        xs.reverse();
                    }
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
                Step::TakeIfEmpty(short) => {
                    if args.is_empty()
                        && let Context(_, list) = &mut result
                        && let Tuple(fields) = &mut **list
                    {
                        fields.truncate(short);
                    }
                }
                Step::NullableOutsideFrame => {
                    let local = self.body.params.open
                        || self.env.contains_key(&Binding::Named("@_".into()));
                    if (!args.is_empty() || !local)
                        && let Context(_, list) = &mut result
                        && let Tuple(fields) = &mut **list
                    {
                        for item in fields {
                            *item = item.clone().nullable();
                        }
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
                Step::SuccessFields => {
                    if let Context(_, list) = &result
                        && let Tuple(items) = &**list
                    {
                        let defined = Tuple(items.iter().map(Ty::defined).collect());
                        self.body.tests.success_lists.insert(site.id(), defined);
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

mod aggregate;
mod ambient;
mod arrays;
use arrays::array_base;

use call::builtins;
mod call;
mod captures;
mod constants;
mod effects;
mod expected;
mod expr;
use call::external;
mod field;
mod file;
pub(crate) use file::file;
mod flow;
mod routine;

mod lists;
mod slices;

use flow::order;
mod patterns;
mod refinement;
use flow::relations;
use relations::Relation;
mod rules;
pub(crate) mod terms;
pub(crate) use refinement::decide;

use crate::{
    Location, Report, Symbol,
    index::{self, Index, qualify},
    ir::{Binding, Op, Program},
    syntax::Expr,
    types::{Bindings, Effects, Names, Ty, Ty::*, Verdict},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone)]
struct Slot {
    witnesses: Option<std::sync::Arc<BTreeSet<usize>>>,
    shape: Option<std::sync::Arc<relations::Shape>>,
    relation: Relation,
    numeric: bool,
    origins: BTreeSet<usize>,
    def: crate::Span,
    current: Ty,
}
type Env = BTreeMap<Binding, Slot>;
#[derive(Default, Copy, Clone, PartialEq)]
enum Arguments {
    #[default]
    Original,
    Shifted(usize, usize),
    Modified,
}
#[derive(Default, Clone)]
struct Body {
    preview: bool,
    exits: bool,
    instances: BTreeMap<(usize, usize), index::Instance>,
    result_class: Option<index::Instance>,
    projections: BTreeMap<(usize, usize), index::Projection>,
    result_path: Option<index::Projection>,
    probe: Option<flow::nested::Probe>,
    counters: BTreeSet<String>,
    text_cases: BTreeSet<usize>,
    optional_inputs: BTreeSet<usize>,
    numeric_tests: BTreeSet<usize>,
    digit_calls: BTreeSet<(usize, usize)>,
    digit_result: Option<bool>,
    isa_tests: BTreeMap<usize, String>,
    conditional_input: Option<index::Tag>,
    open_arguments: bool,
    required_package: Option<String>,
    invocant: Option<usize>,
    classes: &'static [String],
    routine: String,
    definition: Option<usize>,
    recursive: bool,
    named_inputs: BTreeSet<usize>,
    demands: index::Demands,
    arguments: Arguments,
    loop_exits: Vec<Vec<Env>>,
    stores: BTreeSet<usize>,
    callback_prefix: usize,
    callback_inputs: BTreeMap<usize, Vec<Ty>>,
    callbacks: BTreeMap<usize, BTreeMap<usize, Ty>>,
    writes: BTreeSet<usize>,
    expected: Option<Ty>,
    facts: order::Facts,
    inputs: BTreeMap<usize, usize>,
    constraints: BTreeMap<usize, Ty>,
    returns: Vec<Ty>,
    scalar_exit: Option<Ty>,
    effects: Effects,
    sources: Vec<crate::rules::Step>,
    uncertain: bool,
}
impl Body {
    // Only the precise node consuming the argument has this identity.
    // A chain may share its start byte, and a later index may differ.
    fn direct_input(&self, site: Expr<'_>) -> Option<usize> {
        if !self.open_arguments || !self.loop_exits.is_empty() {
            return None;
        }
        let span = site.span();
        match self.arguments {
            Arguments::Shifted(start, end) if span == (start..end) => Some(0),
            Arguments::Original
                if site.kind() == "array_element_expression" && site.first()?.text() == "$_" =>
            {
                usize::try_from(aggregate::decimal_offset(site.get("index"))?).ok()
            }
            _ => None,
        }
    }
    fn change_arguments(&mut self, change: Arguments) {
        if self.arguments == Arguments::Original {
            self.arguments = change;
        }
    }
    fn result_type(&self, tail: Ty) -> Ty {
        let result = self.returns.iter().cloned().fold(tail, Ty::join);
        match &self.scalar_exit {
            Some(scalar) => builtins::contexts(scalar.clone(), result),
            None => result,
        }
    }
}
struct Check<'a> {
    path: &'a str,
    program: &'a Program<'a>,
    pkg: String,
    hierarchy: &'a index::hierarchy::Hierarchy,
    idx: index::lookup::Lookup<'a>,
    names: &'a Names,
    params: Vec<String>,
    rules: &'a crate::rules::Rules,
    constants: BTreeMap<String, Ty>,
    imports: BTreeMap<String, String>,
    env: Env,
    body: Body,
    out: &'a mut Report,
    depth: usize,
    array_items: BTreeMap<usize, Ty>,
    given: Vec<crate::types::Judgment>,
}

impl Check<'_> {
    fn bind_arguments(&mut self, site: Expr<'_>, inputs: &[Ty]) {
        self.env.insert(
            Binding::Named("@_".into()),
            Slot {
                witnesses: None,
                shape: None,
                relation: Relation::None,
                numeric: false,
                origins: Default::default(),
                def: site.span(),
                current: Tuple(inputs.to_vec()),
            },
        );
    }
    fn symbol(&mut self, n: Expr<'_>, ty: Ty, def: Location, declaration: bool) {
        self.out.symbols.push(Symbol {
            name: n.text().into(),
            span: n.span(),
            ty,
            def,
            declaration,
        })
    }
    fn define(&mut self, n: Expr<'_>, declared: Option<Ty>, current: Ty) {
        self.body.facts.invalidate(n.text());
        let def = n.span();
        if let Some(bound) = declared {
            self.out.storage.insert(def.start, bound);
        }
        self.symbol(
            n,
            current.clone(),
            Location {
                file: self.path.into(),
                span: def.clone(),
            },
            true,
        );
        self.env.insert(
            self.program.binding(n),
            Slot {
                witnesses: None,
                shape: None,
                relation: Relation::None,
                numeric: false,
                origins: BTreeSet::from([def.start]),
                def,
                current,
            },
        );
    }
    fn read(&mut self, n: Expr<'_>) -> Ty {
        let key = self.program.binding(n);
        let Some(slot) = self.env.get(&key) else {
            return self.incoming(&key);
        };
        if slot.is_implicit() {
            return slot.current.clone();
        }
        let slot = slot.clone();
        self.describe_instance(n);
        self.symbol(
            n,
            slot.current.clone(),
            Location {
                file: self.path.into(),
                span: slot.def,
            },
            false,
        );
        slot.current
    }
    fn describe_instance(&mut self, n: Expr<'_>) {
        if n.kind() == "scalar"
            && let Some(identity) = self.instance(n)
        {
            let class = match identity {
                index::Instance::Fixed(class) => class,
                index::Instance::Invocant => return,
            };
            self.out.dispatch.insert(n.span().start, class);
        }
    }
    fn constrain(&mut self, n: Expr<'_>, ty: &Ty) {
        let Some(slot) = self.env.get(&self.program.binding(n)) else {
            return;
        };
        let Some(&i) = self.body.inputs.get(&slot.def.start) else {
            return;
        };
        if slot.numeric && *ty == Num {
            return;
        }
        if *ty == Num
            && let Some(tag) = &self.body.conditional_input
            && tag.input != i
        {
            self.body.demands.numeric.insert((tag.clone(), i));
            self.out
                .guarded_uses
                .entry(slot.def.start)
                .or_default()
                .insert(format!(
                    "Num when arg {} matches {}",
                    tag.input + 1,
                    tag.values.join(" or ")
                ));
            return;
        }
        let optional;
        let ty = if self.body.optional_inputs.contains(&slot.def.start) {
            optional = ty.clone().nullable();
            &optional
        } else {
            ty
        };
        if *ty != Unknown && !ty.uncertain() {
            self.body
                .constraints
                .entry(i)
                .and_modify(|old| {
                    if old.accepts(ty) == Verdict::Ok {
                        *old = ty.clone()
                    } else if ty.accepts(old) != Verdict::Ok {
                        *old = Unknown
                    }
                })
                .or_insert_with(|| ty.clone());
        }
    }
    fn expect(&mut self, n: Expr<'_>, want: &Ty, got: &Ty, context: &str) {
        if *got == Unknown {
            self.constrain(n, want)
        }
        match crate::subtype::check(got, want, &self.given, None) {
            Verdict::Ok => {}
            Verdict::Error => self.out.emit(
                n.span(),
                "TypeMismatch",
                format!(
                    "{context}: expected {}, got {}",
                    want.notation(),
                    got.notation()
                ),
            ),
            Verdict::Unchecked if *want != Unknown => self.out.emit(
                n.span(),
                "Unchecked",
                format!("{context}: cannot verify {}", want.notation()),
            ),
            _ => {}
        }
    }
}

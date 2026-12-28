mod aggregate;
mod ambient;
mod arrays;
mod body;
mod call;
mod captures;
mod cardinality;
mod constants;
mod effects;
mod expected;
mod expr;
mod field;
mod file;
mod flow;
mod initialization;
mod lists;
mod modifiers;
mod parameters;
mod patterns;
mod record_reads;
mod refinement;
mod results;
mod routine;
mod rules;
mod slices;
pub(crate) mod terms;
mod unpack;

use aggregate::aggregate_base;
use body::{Arguments, Body};
use call::{builtins, external};
pub(crate) use file::{Reads, file};
use flow::{Mutation, Store, order, relations};
pub(crate) use refinement::decide;
use relations::Relation;
use results::Results;

use crate::{
    Location, Report, Symbol,
    index::{self, Index, NumericUse, qualify},
    ir::{Binding, Op, Program},
    stdlib::policy::Event,
    syntax::Expr,
    types::{Bindings, Effects, Names, Ty, Ty::*, Verdict},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, PartialEq)]
struct Slot {
    // Contract of a referenced record. Unlike a lexical annotation it
    // follows the referent across aliases and ends on reassignment.
    referent: Option<std::sync::Arc<Ty>>,
    witnesses: Option<std::sync::Arc<BTreeSet<usize>>>,
    shape: Option<std::sync::Arc<relations::Shape>>,
    relation: Relation,
    numeric: bool,
    // Origins overapproximate possible targets. Equal nonempty identities
    // additionally prove that two references still point to the same target.
    identity: Option<usize>,
    origins: BTreeSet<usize>,
    def: crate::Span,
    current: Ty,
}
type Env = BTreeMap<Binding, Slot>;

struct Check<'a> {
    catalog: &'static crate::stdlib::catalog::Catalog,
    annotations: &'a index::Annotations,
    path: &'a str,
    program: &'a Program<'a>,
    pkg: String,
    hierarchy: &'a index::hierarchy::Hierarchy,
    idx: index::lookup::Lookup<'a>,
    names: &'a Names,
    field_sites: BTreeSet<usize>,
    layouts: &'a index::classes::Layouts,
    rules: &'a crate::rules::Rules,
    constants: BTreeMap<String, Ty>,
    imports: BTreeMap<String, String>,
    env: Env,
    body: Body,
    out: &'a mut Report,
    depth: usize,
    // Sites split by the enclosing list during this file check.
    unary_sites: BTreeSet<usize>,
    array_items: BTreeMap<usize, Ty>,
    given: Vec<crate::types::Judgment>,
}

impl Check<'_> {
    fn bind_arguments(&mut self, site: Expr<'_>, inputs: &[Ty]) {
        self.env.insert(
            Binding::Named("@_".into()),
            Slot {
                referent: None,
                witnesses: None,
                shape: None,
                relation: Relation::None,
                numeric: false,
                identity: None,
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
    // A declaration used as an output argument starts uninitialized.
    // Advertise its type only after the operation reaches the write.
    fn infer_declaration(&mut self, dest: Expr<'_>, ty: &Ty) {
        if let Some(symbol) = self
            .out
            .symbols
            .iter_mut()
            .rev()
            .find(|s| s.declaration && s.span == dest.span())
        {
            symbol.ty = ty.clone();
        }
    }

    fn define(&mut self, n: Expr<'_>, declared: Option<Ty>, current: Ty) {
        self.body.flow.facts.invalidate(n.text());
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
                referent: None,
                witnesses: None,
                shape: None,
                relation: Relation::None,
                numeric: false,
                identity: Some(def.start),
                origins: BTreeSet::from([def.start]),
                def,
                current,
            },
        );
    }
    fn read(&mut self, n: Expr<'_>) -> Ty {
        let key = self.program.binding(n);
        let Some(slot) = self.env.get(&key) else {
            if self.body.native_method
                && n.text() == "$self"
                && let Some(owner) = self.names.get("__PACKAGE__")
            {
                return owner.body.clone();
            }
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
        let Some(&i) = self.body.params.positions.get(&slot.def.start) else {
            return;
        };
        // A demand on the converted value is not a demand on the reference.
        if self
            .body
            .params
            .converted_references
            .contains(&slot.def.start)
        {
            if *ty == Num {
                self.out.emit(
                    n.span(),
                    "Unchecked",
                    "cannot establish numeric value after reassignment",
                );
            }
            return;
        }
        if slot.numeric && *ty == Num {
            return;
        }
        if *ty == Num
            && let Some(tag) = &self.body.tests.conditional_input
            && tag.input != i
        {
            self.body.params.demands.numeric.insert((tag.clone(), i));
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
        let ty = if self.body.params.optional.contains(&slot.def.start) {
            optional = ty.clone().nullable();
            &optional
        } else {
            ty
        };
        if *ty != Unknown && !ty.uncertain() {
            self.body
                .params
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
        self.compare_value(n, want, got, context)
    }
    // A value already synthesized in another scope can be checked here,
    // but must not constrain a binding in the current environment.
    fn compare_value(&mut self, n: Expr<'_>, want: &Ty, got: &Ty, context: &str) {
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

impl<'a> Check<'a> {
    fn lineage<'s>(&self, class: &'s str) -> impl Iterator<Item = &'s str> + use<'s, 'a>
    where
        'a: 's,
    {
        self.idx.read_class(class);
        self.hierarchy.lineage(class)
    }
}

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
mod flow;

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
    Shifted(usize),
    Modified,
}
#[derive(Default, Clone)]
struct Body {
    preview: bool,
    exits: bool,
    instances: BTreeMap<(usize, usize), index::Instance>,
    result_class: Option<index::Instance>,
    probe: Option<flow::nested::Probe>,
    counters: BTreeSet<String>,
    text_cases: BTreeSet<usize>,
    optional_inputs: BTreeSet<usize>,
    numeric_tests: BTreeSet<usize>,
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

pub(crate) fn file(
    path: &str,
    root: Expr<'_>,
    scope: &index::Scope<'_>,
    program: &Program<'_>,
    idx: &Index,
    out: &mut Report,
) -> (Index, BTreeSet<String>) {
    let mut updates = Index::new();
    let mut c = Check {
        path,
        program,
        pkg: "main".into(),
        hierarchy: &scope.hierarchy,
        idx: index::lookup::Lookup::new(idx),
        names: &scope.packages["main"],
        params: vec![],
        rules: scope.rules,
        constants: BTreeMap::new(),
        imports: BTreeMap::new(),
        env: Env::new(),
        body: Body::default(),
        out,
        depth: 0,
        array_items: BTreeMap::new(),
        given: vec![],
    };
    for item in root.children() {
        let saved = item
            .package_block()
            .then(|| (c.pkg.clone(), c.env.clone(), c.imports.clone()));
        let mut entries = None;
        let stmts = if saved.is_some() {
            item.children()
        } else {
            vec![item]
        };
        for (i, n) in stmts.iter().copied().enumerate() {
            match n.kind() {
                "package_statement" if n.child("block").is_none() => {
                    c.pkg = n.get("name").into();
                    c.names = &scope.packages[&c.pkg];
                    c.imports.clear();
                }
                "use_statement" if n.get("module") == "constant" => c.constants(n),
                "use_statement" => {
                    c.import_instance(n);
                    let module = n.get("module");
                    let names = match crate::extension::import_list(n) {
                        Some(items) => items.into_iter().map(|(name, _)| name).collect::<Vec<_>>(),
                        None => scope
                            .defaults
                            .get(module)
                            .map(|names| names.iter().map(String::as_str).collect())
                            .unwrap_or_else(|| external::defaults(module)),
                    };
                    for name in names
                        .into_iter()
                        .flat_map(|name| call::api::imports(module, name))
                    {
                        if !scope.blocked.contains(&(n.span().start, name.into())) {
                            c.imports.insert(name.into(), qualify(module, name));
                        }
                    }
                }
                "subroutine_declaration_statement" => {
                    let Some(name) = n.field("name") else {
                        continue;
                    };
                    let id = qualify(&c.pkg, name.text());
                    let Some(mut f) = idx.get(&id).cloned() else {
                        continue;
                    };
                    let Some(block) = n.field("body") else {
                        if f.def.file != path || f.def.span != name.span() {
                            continue;
                        }
                        c.symbol(name, Fn(Box::new(f.sig)), f.def, true);
                        continue;
                    };
                    c.given = f.sig.requires.clone();
                    c.params = f.sig.vars.clone();
                    let env = c.env.clone();
                    if saved.is_some() {
                        let map = entries.get_or_insert_with(|| c.sibling_entries(&stmts[i..]));
                        if let Some(input) = map.get(name.text()) {
                            flow::nested::enter(&mut c.env, input);
                        }
                    }
                    // Sibling subs share the pad. An initially empty hash
                    // is not permanently empty once a sibling writes it.
                    for slot in c.env.values_mut() {
                        if matches!(&slot.current,Hash(t) if **t==Never)
                            && let Some(t) = c
                                .out
                                .hash_writes
                                .get(&slot.def.start)
                                .filter(|t| **t != Never)
                        {
                            slot.current = Hash(Box::new(t.clone()));
                        } else if saved.is_some() && !c.out.storage.contains_key(&slot.def.start) {
                            // Sibling entry points can run after a later
                            // initializer has populated a shared collection.
                            match &slot.current {
                                Hash(t) if **t == Never => slot.current = Hash(Box::new(Unknown)),
                                Array(t) if **t == Never => slot.current = Unknown.array(),
                                Tuple(items) if items.is_empty() => slot.current = Unknown.array(),
                                _ => (),
                            }
                        }
                    }
                    let old = std::mem::take(&mut c.body);
                    c.body.definition = Some(name.span().start);
                    let infer_result =
                        !f.annotated || n.header().is_some_and(|h| h.result.is_none());
                    if !infer_result {
                        c.body.expected = Some(f.sig.ret.clone());
                    }
                    if n.child("signature").is_none() && !f.annotated {
                        c.body.routine = name.text().to_owned();
                        c.body.classes = c.input_classes(name.text());
                        c.body.open_arguments = true;
                        let vars = index::implicit_parameters(n);
                        c.body.invocant = vars.first().map(|v| v.span().start);
                        for (i, v) in vars.iter().enumerate() {
                            c.body.inputs.insert(v.span().start, i);
                        }
                        if !vars.is_empty() {
                            c.bind_arguments(name, &f.sig.args);
                        }
                    }
                    for (i, param) in index::params(n).iter().enumerate() {
                        if let Some(var) = param.child("scalar") {
                            let ty = f.sig.args.get(i).cloned().unwrap_or(Unknown);
                            if i == 0 {
                                c.body.invocant = Some(var.span().start);
                            }
                            if ty == Unknown {
                                c.body.inputs.insert(var.span().start, i);
                            }
                            if let Some(default) = param.field("default") {
                                let actual = c.expr(default);
                                c.check_arg(default, &ty, &actual, "default argument")
                            }
                            c.define(var, Some(ty.clone()), ty);
                        }
                    }
                    for g in &c.given {
                        if let crate::types::Judgment::Condition(s) = g {
                            for p in s.split("&&") {
                                c.body.facts.add(p, true)
                            }
                        }
                    }
                    let tail = c.block(block, true);
                    f.mutates = index::params(n)
                        .iter()
                        .enumerate()
                        .filter_map(|(i, p)| {
                            c.body
                                .writes
                                .contains(&p.child("scalar")?.span().start)
                                .then_some(i)
                        })
                        .collect();
                    f.mutates.extend(
                        c.body
                            .inputs
                            .iter()
                            .filter_map(|(site, pos)| c.body.writes.contains(site).then_some(*pos)),
                    );
                    for (&i, ty) in &c.body.constraints {
                        if let Some(arg) = f.sig.args.get_mut(i) {
                            *arg = if *ty == Num && c.body.text_cases.contains(&i) {
                                Num.join(Str)
                            } else {
                                ty.clone()
                            }
                        }
                    }
                    f.demands.clone_from(&c.body.demands);
                    for d in &f.demands.calls {
                        let op = d.method.as_deref().unwrap_or("CALL");
                        c.out
                            .requirements
                            .entry(name.span().start)
                            .or_default()
                            .insert(format!("arg {}: {op}/{}", d.input + 1, d.arguments.len()));
                    }
                    f.instance = c.body.result_class.clone();
                    if infer_result {
                        index::infer::result_bound(
                            &mut f,
                            c.body.result_type(tail),
                            c.body.recursive,
                        );
                    }
                    let bound = f.sig.effects.as_ref().filter(|_| f.explicit_effects);
                    c.check_effects(name, &id, bound);
                    if !f.explicit_effects {
                        f.sig.effects = (!c.body.uncertain).then(|| c.body.effects.clone());
                    }
                    c.symbol(name, Fn(Box::new(f.sig.clone())), f.def.clone(), true);
                    // A duplicate declaration already has a diagnostic. Only the
                    // indexed body may publish a result for this name.
                    if f.def.file == path && f.def.span == name.span() {
                        if f.widened {
                            c.out.emit(
                                name.span(),
                                "Unchecked",
                                "inferred result exceeds inference budget",
                            );
                        }
                        updates.insert(id, f);
                    }
                    c.given.clear();
                    c.params.clear();
                    c.body = old;
                    c.env = env;
                }
                "phaser_statement" if n.text().starts_with("BEGIN") => {
                    if let Some(block) = n.child("block") {
                        // The phase provider owns compile-time declarations and
                        // arbitrary Perl. Follow initializers of visible storage.
                        for stmt in block.children() {
                            if c.initializes_outer(stmt) {
                                c.expr(stmt);
                            }
                        }
                    }
                }
                "phaser_statement" | "use_version_statement" | "pod" | "comment" => {}
                "expression_statement"
                    if n.declaration()
                        || n.first()
                            .is_some_and(|x| scope.projected.contains(&x.span().start)) => {}
                _ => {
                    c.expr(n);
                }
            }
        }
        if let Some((pkg, env, imports)) = saved {
            c.restore_locals(env);
            c.names = &scope.packages[&pkg];
            c.pkg = pkg;
            c.imports = imports;
        }
    }
    c.finish_collections();
    (updates, c.idx.finish())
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

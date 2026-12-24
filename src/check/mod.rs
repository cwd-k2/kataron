mod alias;
mod call;
mod effects;
mod expected;
mod expr;
mod flow;
mod lists;
mod named;
mod order;
mod patterns;
mod refinement;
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
    origins: BTreeSet<usize>,
    def: crate::Span,
    current: Ty,
}
type Env = BTreeMap<Binding, Slot>;
#[derive(Default)]
struct Body {
    open_arguments: bool,
    writes: BTreeSet<usize>,
    expected: Option<Ty>,
    facts: order::Facts,
    inputs: BTreeMap<usize, usize>,
    constraints: BTreeMap<usize, Ty>,
    returns: Vec<Ty>,
    effects: Effects,
    sources: Vec<crate::rules::Step>,
    uncertain: bool,
}
struct Check<'a> {
    path: &'a str,
    program: &'a Program<'a>,
    pkg: String,
    idx: &'a Index,
    names: &'a Names,
    params: Vec<String>,
    rules: &'a crate::rules::Rules,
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
) -> Index {
    let mut updates = Index::new();
    let mut c = Check {
        path,
        program,
        pkg: "main".into(),
        idx,
        names: &scope.packages["main"],
        params: vec![],
        rules: scope.rules,
        imports: BTreeMap::new(),
        env: Env::new(),
        body: Body::default(),
        out,
        depth: 0,
        array_items: BTreeMap::new(),
        given: vec![],
    };
    for n in root.children() {
        match n.kind() {
            "package_statement" if n.child("block").is_none() => {
                c.pkg = n.get("name").into();
                c.names = &scope.packages[&c.pkg];
                c.imports.clear();
            }
            "use_statement" => {
                if let Some(q) = n.child("quoted_word_list") {
                    for f in q.get("content").split_whitespace() {
                        if scope.blocked.contains(&(n.span().start, f.into())) {
                            continue;
                        }
                        c.imports.insert(f.into(), qualify(n.get("module"), f));
                    }
                } else if let Some(defaults) = scope.defaults.get(n.get("module")) {
                    let args = n.text().trim_end_matches(';').trim_end();
                    if args.ends_with(n.get("module")) {
                        for name in defaults {
                            c.imports
                                .insert(name.clone(), qualify(n.get("module"), name));
                        }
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
                    c.symbol(name, Fn(Box::new(f.sig)), f.def, true);
                    continue;
                };
                c.given = f.sig.requires.clone();
                c.params = f.sig.vars.clone();
                let env = c.env.clone();
                let old = std::mem::take(&mut c.body);
                let infer_result = !f.annotated || n.header().is_some_and(|h| h.result.is_none());
                if !infer_result {
                    c.body.expected = Some(f.sig.ret.clone());
                }
                if n.child("signature").is_none() && !f.annotated {
                    c.body.open_arguments = true;
                    let vars = index::implicit_parameters(n);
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
                for (&i, ty) in &c.body.constraints {
                    if let Some(arg) = f.sig.args.get_mut(i) {
                        *arg = ty.clone()
                    }
                }
                if infer_result {
                    index::infer::result_bound(
                        &mut f,
                        c.body.returns.iter().cloned().fold(tail, Ty::join),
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
    updates
}
impl Check<'_> {
    fn bind_arguments(&mut self, site: Expr<'_>, inputs: &[Ty]) {
        self.env.insert(
            Binding::Named("@_".into()),
            Slot {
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
                origins: BTreeSet::from([def.start]),
                def,
                current,
            },
        );
    }
    fn read(&mut self, n: Expr<'_>) -> Ty {
        let Some(slot) = self.env.get(&self.program.binding(n)).cloned() else {
            return Unknown;
        };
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
    fn constrain(&mut self, n: Expr<'_>, ty: &Ty) {
        let Some(slot) = self.env.get(&self.program.binding(n)) else {
            return;
        };
        let Some(&i) = self.body.inputs.get(&slot.def.start) else {
            return;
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

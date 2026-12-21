mod call;
mod expected;
mod expr;
mod flow;
mod named;
mod patterns;
mod rules;

use crate::{
    Location, Report, Symbol,
    index::{self, Index, qualify},
    syntax::Expr,
    types::{Bindings, Names, Ty, Ty::*, Verdict},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone)]
struct Slot {
    def: Location,
    declared: Option<Ty>,
    current: Ty,
}
type Env = BTreeMap<String, Slot>;
#[derive(Default)]
struct Body {
    expected: Option<Ty>,
    returns: Vec<Ty>,
    effects: BTreeSet<String>,
    uncertain: bool,
}
struct Check<'a> {
    path: &'a str,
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
    idx: &Index,
    out: &mut Report,
) -> Index {
    let mut updates = Index::new();
    let mut c = Check {
        path,
        pkg: "main".into(),
        idx,
        names: &scope.names,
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
            "package_statement" => {
                c.pkg = n.get("name").into();
                c.imports.clear();
            }
            "use_statement" => {
                if let Some(q) = n.child("quoted_word_list") {
                    for f in q.get("content").split_whitespace() {
                        c.imports.insert(f.into(), qualify(n.get("module"), f));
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
                if f.annotated {
                    c.body.expected = Some(f.sig.ret.clone());
                }
                for (i, param) in index::params(n).iter().enumerate() {
                    if let Some(var) = param.child("scalar") {
                        let ty = f.sig.args.get(i).cloned().unwrap_or(Unknown);
                        if let Some(default) = param.field("default") {
                            let actual = c.expr(default);
                            c.check_arg(default, &ty, &actual, "default argument")
                        }
                        c.define(var, Some(ty.clone()), ty);
                    }
                }
                let tail = c.block(block, true);
                if !f.annotated {
                    f.sig.ret = c.body.returns.iter().cloned().fold(tail, Ty::join);
                }
                if let Some(bound) = f.sig.effects.as_ref().filter(|_| f.explicit_effects) {
                    let missing = c
                        .body
                        .effects
                        .difference(bound)
                        .cloned()
                        .collect::<Vec<_>>();
                    if !missing.is_empty() {
                        c.out.emit(
                            name.span(),
                            "EffectMismatch",
                            format!("undeclared effects: {}", missing.join(", ")),
                        )
                    }
                    if c.body.uncertain {
                        c.out.emit(
                            name.span(),
                            "Unchecked",
                            "cannot establish the effect bound",
                        )
                    }
                } else {
                    f.sig.effects = (!c.body.uncertain).then(|| c.body.effects.clone())
                }
                c.symbol(name, Fn(Box::new(f.sig.clone())), f.def.clone(), true);
                updates.insert(id, f);
                c.given.clear();
                c.params.clear();
                c.body = old;
                c.env = env;
            }
            "phaser_statement" | "use_version_statement" | "pod" | "comment" => {}
            "expression_statement"
                if n.first()
                    .is_some_and(|x| scope.projected.contains(&x.span().start)) => {}
            _ => {
                c.expr(n);
            }
        }
    }
    updates
}
impl Check<'_> {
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
        let def = Location {
            file: self.path.into(),
            span: n.span(),
        };
        self.symbol(n, current.clone(), def.clone(), true);
        self.env.insert(
            n.text().into(),
            Slot {
                def,
                declared,
                current,
            },
        );
    }
    fn read(&mut self, n: Expr<'_>) -> Ty {
        if let Some(slot) = self.env.get(n.text()).cloned() {
            self.symbol(n, slot.current.clone(), slot.def, false);
            slot.current
        } else {
            Unknown
        }
    }
    fn expect(&mut self, n: Expr<'_>, want: &Ty, got: &Ty, context: &str) {
        match crate::subtype::check(got, want, &self.given, None) {
            Verdict::Ok => {}
            Verdict::Error => self.out.emit(
                n.span(),
                "TypeMismatch",
                format!("{context}: expected {want}, got {got}"),
            ),
            Verdict::Unchecked if *want != Unknown => self.out.emit(
                n.span(),
                "Unchecked",
                format!("{context}: cannot verify {want}"),
            ),
            _ => {}
        }
    }
}

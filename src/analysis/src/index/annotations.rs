//! Explicit source contracts are stable across inference rounds. In particular,
//! a missing annotation must not become a runtime guard after inference.
use super::*;
use crate::signature::contract;
use crate::types::{Judgment, Ty};

type Parsed<T> = Result<T, String>;
#[derive(Clone, Default)]
pub struct Annotations {
    locals: lexical::Locals,
    headers: BTreeMap<usize, Parsed<Sig>>,
    values: BTreeMap<usize, Parsed<(Ty, Vec<Judgment>)>>,
    checks: BTreeMap<usize, Parsed<Ty>>,
    dictionaries: BTreeMap<usize, Parsed<(String, Vec<Judgment>)>>,
    results: BTreeMap<usize, Parsed<Ty>>,
}
impl Annotations {
    pub(crate) fn collect<'a>(
        path: &str,
        root: Expr<'_>,
        statements: &[(&str, Expr<'_>)],
        lookup: impl std::ops::Fn(&str) -> Option<&'a Names>,
        outer: &[String],
        out: &mut Report,
    ) -> Self {
        let mut sites = Self::default();
        let Some(c) = root.contracts() else {
            return sites;
        };
        if c.terms.is_empty()
            && c.subs.is_empty()
            && c.variables.is_empty()
            && c.validations.is_empty()
        {
            return sites;
        }
        let mut environments = BTreeMap::new();
        for &(pkg, node) in statements {
            let Some(names) = lookup(pkg) else { continue };
            if node.kind() == "package_statement" {
                continue;
            }
            let mut params = outer.to_vec();
            if let Some(class) = names.get("__PACKAGE__") {
                params.extend(class.params.clone())
            }
            let env = environments
                .entry(pkg)
                .or_insert_with(|| lexical::Environment::new(names));
            let mut stack = vec![(node, params)];
            while let Some((n, mut vars)) = stack.pop() {
                let at = n.span().start;
                env.leave_before(at);
                if n.kind() == "expression_statement"
                    && let Some((span, text, h)) = c.terms.get(&at)
                {
                    if text.starts_with("def")
                        && !text.starts_with("def $")
                        && let Some(block) = n.lexical_block()
                    {
                        env.define(
                            path,
                            (span, text, h),
                            (&vars, block.end),
                            &mut sites.locals,
                            out,
                        );
                    }
                    continue;
                }
                let names = env.names();
                if let Some(h) = n.header() {
                    let local;
                    let scope = if h.returns_receiver()
                        || h.args
                            .first()
                            .is_some_and(|t| t.as_deref() == Some("__CLASS__"))
                    {
                        let mut bound = names.clone();
                        if let Some(owner) = names.get("__PACKAGE__") {
                            bound.insert("__CLASS__".into(), owner.clone());
                        }
                        local = bound;
                        &local
                    } else {
                        names
                    };
                    let sig =
                        contract::signature(h, scope, &vars, crate::source::is_interface(path));
                    if let Ok(s) = &sig {
                        vars.extend_from_slice(&s.vars);
                    }
                    sites.headers.insert(at, sig);
                }
                if let Some(text) = n.contract() {
                    sites
                        .values
                        .entry(at)
                        .or_insert_with(|| contract::constrained(text, names, &vars));
                }
                if let Some(raw) = c.validations.get(&at)
                    && let Some(f) = n.field("function")
                {
                    let ty = contract::value(raw, names, &vars);
                    if f.text() == "resolve" {
                        sites.dictionaries.insert(
                            at,
                            ty.as_ref().map_err(Clone::clone).and_then(|t| {
                                dictionary::resolve(names, t)
                                    .map(|(key, goals)| (key.into(), goals))
                            }),
                        );
                    }
                    if f.text() == "validate" {
                        sites.results.insert(
                            at,
                            contract::value(
                                &format!("Result<{raw}, ValidationError>"),
                                names,
                                &vars,
                            ),
                        );
                    }
                    sites.checks.insert(at, ty);
                }
                stack.extend(
                    n.children()
                        .into_iter()
                        .rev()
                        .map(|child| (child, vars.clone())),
                );
            }
        }
        sites
    }
    pub fn local_body(&self, name: &str, at: usize) -> Option<&Ty> {
        self.locals.body(name, at)
    }
    pub fn signature(&self, at: usize) -> Parsed<Sig> {
        self.headers.get(&at).ok_or("missing signature")?.clone()
    }
    pub(crate) fn constrained(&self, at: usize) -> Parsed<(Ty, Vec<Judgment>)> {
        self.values.get(&at).ok_or("missing annotation")?.clone()
    }
    pub fn variable(&self, at: usize) -> Parsed<Ty> {
        self.constrained(at).map(|(ty, _)| ty)
    }
    pub fn validation(&self, at: usize) -> Parsed<Ty> {
        self.checks
            .get(&at)
            .ok_or("missing validation type")?
            .clone()
    }
    pub(crate) fn result(&self, at: usize) -> Parsed<Ty> {
        self.results
            .get(&at)
            .ok_or("missing validation result")?
            .clone()
    }
    pub fn dictionary(&self, at: usize) -> Parsed<(String, Vec<Judgment>)> {
        self.dictionaries
            .get(&at)
            .ok_or("missing dictionary")?
            .clone()
    }
}

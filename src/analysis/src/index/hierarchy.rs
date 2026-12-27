//! Literal inheritance, Perl's default DFS order and explicit C3.
//! No module is loaded and no class is synthesized from a method name.
use super::*;
use crate::Document;
mod application;
mod order;
pub(crate) mod overload;
mod roles;
use crate::stdlib::dispatch::{Algorithm, DISPATCH, Directive};
use providers::attributes::MemberShape;
type Symbols = BTreeMap<String, BTreeMap<String, MemberShape>>;

fn declare(symbols: &mut Symbols, pkg: &str, name: &str, shape: MemberShape) {
    symbols
        .entry(pkg.into())
        .or_default()
        .entry(name.into())
        .and_modify(|prior| *prior = MemberShape::Opaque)
        .or_insert(shape);
}
use std::collections::BTreeSet;

#[derive(Default, PartialEq)]
struct Source {
    overloads: overload::Overloads,
    roles: BTreeMap<String, roles::Role>,
    symbols: Symbols,
    edges: Edges,
    policies: BTreeMap<String, Algorithm>,
}
impl Source {
    fn is_empty(&self) -> bool {
        self.overloads.is_empty()
            && self.roles.is_empty()
            && self.symbols.is_empty()
            && self.edges.is_empty()
            && self.policies.is_empty()
    }
}

/// Join along the effective dispatch path. Later additive modifiers
/// cannot erase an earlier replacement or unresolved composition.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Modifier {
    #[default]
    Plain,
    Additive,
    Replacing,
    Unresolved,
}
impl Modifier {
    pub(crate) fn active(self) -> bool {
        self != Self::Plain
    }
    pub(crate) fn replaces(self) -> bool {
        self >= Self::Replacing
    }
}

/// A method and the wrappers encountered before dispatch stopped.
#[derive(Clone, Copy)]
pub(crate) struct Dispatch<'a> {
    pub function: &'a Function,
    pub modifier: Modifier,
}

pub(crate) enum Method<'a> {
    Typed(Dispatch<'a>),
    Reader,
}
impl<'a> Method<'a> {
    pub(crate) fn dispatch(self) -> Option<Dispatch<'a>> {
        match self {
            Self::Typed(d) => Some(d),
            Self::Reader => None,
        }
    }

    pub(crate) fn reader(&self) -> bool {
        match self {
            Self::Reader => true,
            Self::Typed(d) => {
                !d.modifier.replaces()
                    && matches!(
                        d.function.generated,
                        Some(Accessor::Property | Accessor::Read)
                    )
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Hierarchy {
    overloads: overload::Overloads,
    sources: BTreeMap<String, Source>,
    roles: BTreeSet<String>,
    symbols: Symbols,
    requirements: BTreeMap<String, BTreeSet<String>>,
    composed: BTreeMap<String, Vec<String>>,
    exports: BTreeMap<String, roles::Exports>,
    dynamic: BTreeSet<String>,
    cyclic: BTreeSet<String>,
    modified: BTreeMap<String, BTreeMap<String, Modifier>>,
    c3: BTreeMap<String, Vec<String>>,
    order: BTreeMap<String, Vec<String>>,
}
type Edges = BTreeMap<String, Option<Vec<String>>>;

pub(crate) use super::providers::class_name;

pub(super) fn parents(list: Expr<'_>) -> Option<Vec<String>> {
    parent_list(list, None)
}
fn parent_list(list: Expr<'_>, skip: Option<&str>) -> Option<Vec<String>> {
    let mut names = vec![];
    for item in list.list() {
        if item.kind() == "quoted_word_list" {
            names.extend(item.get("content").split_whitespace());
        } else {
            let value = extension::literal(item)?;
            if Some(value) != skip {
                names.push(value)
            }
        }
    }
    (!names.is_empty() && names.iter().all(|s| class_name(s)))
        .then(|| names.into_iter().map(String::from).collect())
}
fn add(edges: &mut Edges, package: &str, parent: Option<Vec<String>>) {
    edges
        .entry(package.into())
        .and_modify(|old| *old = None)
        .or_insert(parent);
}
fn read(doc: &Document) -> Source {
    let mut overloads = overload::Overloads::default();
    let mut roles = BTreeMap::<String, roles::Role>::new();
    let mut package = "main";
    let mut edges = Edges::new();
    let mut policies = BTreeMap::new();
    let mut frameworks = BTreeMap::new();
    let mut symbols = Symbols::new();
    for (pkg, node) in doc.root().module_items() {
        if node.kind() == "use_statement"
            && matches!(
                DISPATCH.directive(node.get("module")),
                Some(Directive::StringOverload(_))
            )
        {
            overloads.read(pkg, node);
        }
        if node.kind() == "use_statement"
            && DISPATCH.directive(node.get("module")) == Some(Directive::Constants)
            && let Some(arg) = node.children().get(1)
            && let Some(name) = arg.list().first().copied().and_then(extension::literal)
            && crate::source::identifier(name)
        {
            declare(&mut symbols, pkg, name, MemberShape::Opaque);
        }
        if node.native_class()
            && let Some(attrs) = node.child("attrlist")
        {
            for attr in attrs.children() {
                if attr.get("name") == DISPATCH.attribute {
                    add(
                        &mut edges,
                        pkg,
                        attr.child("attribute_value").map(|v| vec![v.text().into()]),
                    );
                }
            }
        }
        if node.kind() == "use_statement"
            && let Some(model) = providers::PROVIDERS.attributes.get(node.get("module"))
        {
            if model.role {
                roles.entry(pkg.into()).or_default().is_role = true;
            }
            frameworks.insert(pkg, model);
        }
        if node.kind() == "expression_statement"
            && let Some(model) = frameworks.get(pkg)
            && let Some(call) = node.first()
        {
            let name = call.get("function");
            if name == model.declaration {
                if let Some(methods) = classes::method_names(call, model) {
                    for (name, shape) in methods {
                        declare(&mut symbols, pkg, name, shape);
                    }
                }
            } else if name == model.parent {
                add(&mut edges, pkg, call.field("arguments").and_then(parents));
            } else if name == model.compose
                || model.role && name == model.require
                || model.modifiers.contains_key(name)
            {
                let spec = roles.entry(pkg.into()).or_default();
                let args = call.field("arguments");
                if name == model.compose {
                    if let Some(edges) = args.and_then(|a| application::applications(a, model)) {
                        spec.uses.extend(edges)
                    } else {
                        spec.dynamic = true
                    }
                } else if name == model.require {
                    if let Some(list) = args.and_then(parents) {
                        spec.requires.extend(list)
                    } else {
                        spec.dynamic = true
                    }
                } else if let Some(names) = args.and_then(application::modifier) {
                    spec.sites
                        .insert(call.span().start, (names.clone(), model.modifiers[name]));
                    let kind = if model.modifiers[name] {
                        Modifier::Replacing
                    } else {
                        Modifier::Additive
                    };
                    for method in names {
                        let prior = spec.modifiers.entry(method).or_default();
                        *prior = (*prior).max(kind);
                    }
                } else {
                    spec.dynamic = true
                }
            }
        }
    }
    let statements = doc.root().children();
    for stmt in statements.into_iter().flat_map(|s| {
        if s.kind() == "phaser_statement"
            && s.text().starts_with("BEGIN")
            && let Some(block) = s.child("block")
            && !block
                .children()
                .iter()
                .any(|n| n.kind() == "package_statement")
        {
            return block.children();
        }
        vec![s]
    }) {
        match stmt.kind() {
            "package_statement" if stmt.child("block").is_none() => package = stmt.get("name"),
            "use_statement" => match DISPATCH.directive(stmt.get("module")) {
                Some(Directive::Parents(flag)) => add(
                    &mut edges,
                    package,
                    stmt.children()
                        .get(1)
                        .copied()
                        .and_then(|list| parent_list(list, Some(flag))),
                ),
                Some(Directive::Order) => {
                    if let Some(arg) = stmt.children().get(1) {
                        policies.insert(
                            package.to_owned(),
                            extension::literal(*arg)
                                .map_or(Algorithm::Unknown, |s| DISPATCH.order(s)),
                        );
                    }
                }
                _ => {
                    if let Some(p) = objects::provider(stmt) {
                        match objects::parent(p, stmt) {
                            Ok(Some(name)) => add(&mut edges, package, Some(vec![name.into()])),
                            Err(()) => add(&mut edges, package, None),
                            Ok(None) => {}
                        }
                    }
                }
            },
            "expression_statement" => {
                let Some(expr) = stmt.first() else { continue };
                if let Some(left) = expr.field("left") {
                    if left.field("variable").unwrap_or(left).text() == DISPATCH.parents {
                        add(&mut edges, package, expr.field("right").and_then(parents));
                    }
                } else if crate::stdlib::array_write(expr.get("function"), false)
                    && expr.field("arguments").is_some_and(|v| {
                        v.list()
                            .first()
                            .is_some_and(|n| n.text() == DISPATCH.parents)
                    })
                {
                    add(&mut edges, package, None);
                }
            }
            _ => {}
        }
    }
    Source {
        overloads,
        symbols,
        edges,
        policies,
        roles,
    }
}

impl Hierarchy {
    pub(crate) fn collect(docs: &BTreeMap<String, Document>, idx: &Index) -> Self {
        let mut h = Self::default();
        let mut all = Edges::new();
        let mut policies = BTreeMap::new();
        for (path, doc) in docs {
            let source = read(doc);
            h.overloads.merge(&source.overloads);
            for (pkg, methods) in &source.symbols {
                for (name, &shape) in methods {
                    declare(&mut h.symbols, pkg, name, shape);
                }
            }
            for (class, base) in &source.edges {
                add(&mut all, class, base.clone());
            }
            for (class, &algorithm) in &source.policies {
                policies
                    .entry(class.clone())
                    .and_modify(|prior| {
                        if *prior != algorithm {
                            *prior = Algorithm::Unknown
                        }
                    })
                    .or_insert(algorithm);
            }
            if !source.is_empty() {
                h.sources.insert(path.clone(), source);
            }
        }
        h.compose(idx);
        for name in all.keys() {
            let c3 = order::c3(name, &all, &mut Default::default(), &mut h.c3);
            let order = match policies.get(name).copied().unwrap_or(Algorithm::Dfs) {
                Algorithm::C3 => c3,
                Algorithm::Dfs => order::dfs(name, &all),
                Algorithm::Unknown => None,
            };
            if let Some(order) = order {
                h.order.insert(name.clone(), order);
            }
        }
        // An opaque ancestor does not hide methods defined earlier in
        // a single-parent chain. Never feed partial orders back into C3.
        for name in all
            .keys()
            .filter(|k| !h.order.contains_key(*k))
            .cloned()
            .collect::<Vec<_>>()
        {
            let mut prefix = vec![name.clone()];
            while let Some(Some(parents)) = all.get(prefix.last().unwrap()) {
                let [base] = parents.as_slice() else { break };
                if prefix.len() >= 128 || prefix.contains(base) {
                    prefix.clear();
                    break;
                }
                prefix.push(base.clone());
            }
            if prefix.len() > 1 {
                h.order.insert(name, prefix);
            }
        }
        h
    }
    pub(crate) fn lineage<'a>(&'a self, package: &'a str) -> impl Iterator<Item = &'a str> {
        std::iter::once(package).chain(
            self.order
                .get(package)
                .into_iter()
                .flatten()
                .skip(1)
                .map(String::as_str),
        )
    }
    pub(crate) fn changed(&self, path: &str, doc: Option<&Document>) -> bool {
        let now = doc.map(read).unwrap_or_default();
        self.sources
            .get(path)
            .map_or(!now.is_empty(), |old| old != &now)
    }
    pub(crate) fn resolve<'a>(
        &self,
        idx: &lookup::Lookup<'a>,
        package: &str,
        name: &str,
    ) -> Option<&'a Function> {
        self.dispatch(idx, package, name).map(|d| d.function)
    }
    pub(crate) fn dispatch<'a>(
        &self,
        idx: &lookup::Lookup<'a>,
        package: &str,
        name: &str,
    ) -> Option<Dispatch<'a>> {
        self.lookup(idx, package, name)?.dispatch()
    }
    pub(crate) fn lookup<'a>(
        &self,
        idx: &lookup::Lookup<'a>,
        package: &str,
        name: &str,
    ) -> Option<Method<'a>> {
        idx.read_class(package);
        let parent = DISPATCH.parent_method(name);
        let method = parent.unwrap_or(name);
        if method.contains("::") {
            return idx.get(method).map(|function| {
                Method::Typed(Dispatch {
                    function,
                    modifier: Modifier::Plain,
                })
            });
        }
        self.search(
            idx,
            self.lineage(package).skip(usize::from(parent.is_some())),
            method,
        )
    }

    // next::method always uses C3, even in a DFS package.
    pub(crate) fn next<'a>(
        &self,
        idx: &lookup::Lookup<'a>,
        package: &str,
        method: &str,
    ) -> Option<Method<'a>> {
        idx.read_class(package);
        self.search(
            idx,
            self.c3.get(package)?.iter().skip(1).map(String::as_str),
            method,
        )
    }
    fn search<'a, 'b>(
        &self,
        idx: &lookup::Lookup<'a>,
        order: impl Iterator<Item = &'b str>,
        method: &str,
    ) -> Option<Method<'a>> {
        let mut fallback = None;
        let mut modifier = Modifier::Plain;
        for owner in order {
            idx.read_class(owner);
            modifier = modifier.max(self.local_modifier(owner, method));
            let origin = self
                .exports
                .get(owner)
                .and_then(|methods| methods.get(method))
                .filter(|set| set.len() == 1)
                .and_then(|set| set.first());
            let inherited = origin.map(|(class, name)| (class.as_str(), name.as_str()));
            for (class, method) in std::iter::once((owner, method)).chain(inherited) {
                if let Some(f) = idx.get(&qualify(class, method)) {
                    return Some(Method::Typed(Dispatch {
                        function: f,
                        modifier,
                    }));
                }
                if let Some(f) = idx.get(&crate::index::MemberKey::Method(class, method).key()) {
                    // HashBase installs its constructor only if can('new')
                    // fails, including the entire inherited lookup.
                    if f.generated == Some(Accessor::Constructor) {
                        fallback.get_or_insert(Dispatch {
                            function: f,
                            modifier,
                        });
                        continue;
                    }
                    if let Some(Accessor::Group(provider)) = &f.generated
                        && !self.lineage(class).any(|c| c == provider)
                    {
                        continue;
                    }
                    return Some(Method::Typed(Dispatch {
                        function: f,
                        modifier,
                    }));
                }
                // An opaque override shadows the inherited contract too.
                if let Some(shape) = self.symbols.get(class).and_then(|s| s.get(method)) {
                    return (*shape == MemberShape::Reader && !modifier.replaces())
                        .then_some(Method::Reader);
                }
            }
        }
        fallback.map(Method::Typed)
    }
}

impl Hierarchy {
    /// Compare observable dispatch and validation facts. Include missing
    /// nodes and old and new descendants, including previously cyclic paths.
    pub(crate) fn changed_keys(&self, next: &Self, keys: &mut BTreeSet<String>) {
        let candidates = [self, next]
            .into_iter()
            .flat_map(|h| {
                h.sources.values().flat_map(|s| {
                    s.roles
                        .keys()
                        .chain(s.symbols.keys())
                        .chain(s.edges.keys())
                        .chain(s.policies.keys())
                        .chain(s.overloads.keys())
                })
            })
            .collect::<BTreeSet<_>>();
        let mut changed = BTreeSet::new();
        for name in candidates {
            // A shadowing declaration matters only to lookups of that
            // name. This includes misses and opaque, unindexed methods.
            let empty = BTreeMap::new();
            let old = self.symbols.get(name).unwrap_or(&empty);
            let new = next.symbols.get(name).unwrap_or(&empty);
            keys.extend(
                old.keys()
                    .chain(new.keys())
                    .filter(|k| old.get(*k) != new.get(*k))
                    .map(|method| MemberKey::Method(name, method).key()),
            );
            if self.overloads.changed(&next.overloads, name)
                || self.order.get(name) != next.order.get(name)
                || self.c3.get(name) != next.c3.get(name)
                || self.composed.get(name) != next.composed.get(name)
                || self.exports.get(name) != next.exports.get(name)
                || self.requirements.get(name) != next.requirements.get(name)
                || self.modified.get(name) != next.modified.get(name)
                || self.dynamic.contains(name) != next.dynamic.contains(name)
                || self.roles.contains(name) != next.roles.contains(name)
                || self.cyclic.contains(name) != next.cyclic.contains(name)
            {
                changed.insert(name.clone());
            }
        }
        // Both tables are transitive. A role's requirement can change even
        // when no method appeared or disappeared on the final class.
        for relation in [&self.composed, &next.composed, &self.order, &next.order] {
            for (name, related) in relation {
                if related.iter().any(|r| changed.contains(r)) {
                    changed.insert(name.clone());
                }
            }
        }
        keys.extend(changed.iter().map(|name| classes::dependency(name)));
    }
}

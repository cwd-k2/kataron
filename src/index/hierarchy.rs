//! Literal single inheritance. Ambiguous or dynamic lists stop a lookup.
//! No module is loaded and no class is synthesized from a method name.
use super::*;
use crate::Document;
use std::collections::BTreeSet;

#[derive(Default)]
pub(crate) struct Hierarchy {
    sources: BTreeMap<String, Edges>,
    parent: Edges,
}
type Edges = BTreeMap<String, Option<String>>;

pub(super) fn class_name(name: &str) -> bool {
    name.split("::").all(|part| {
        part.starts_with(|c: char| c.is_alphabetic() || c == '_')
            && part.chars().all(|c| c.is_alphanumeric() || c == '_')
    })
}

fn parents(list: Expr<'_>) -> Option<String> {
    let mut names = vec![];
    for item in list.list() {
        if item.kind() == "quoted_word_list" {
            names.extend(item.get("content").split_whitespace());
        } else {
            let value = extension::literal(item)?;
            if value != "-norequire" {
                names.push(value)
            }
        }
    }
    match names.as_slice() {
        [name] if class_name(name) => Some((*name).into()),
        _ => None,
    }
}
fn add(edges: &mut Edges, package: &str, parent: Option<String>) {
    edges
        .entry(package.into())
        .and_modify(|old| *old = None)
        .or_insert(parent);
}
fn read(doc: &Document) -> Edges {
    let mut package = "main";
    let mut edges = Edges::new();
    for stmt in doc.root().children() {
        match stmt.kind() {
            "package_statement" if stmt.child("block").is_none() => package = stmt.get("name"),
            "use_statement" if matches!(stmt.get("module"), "parent" | "base") => {
                add(
                    &mut edges,
                    package,
                    stmt.children().get(1).copied().and_then(parents),
                );
            }
            "use_statement" => {
                if let Some(p) = objects::provider(stmt) {
                    match p.parent(stmt) {
                        Ok(Some(name)) => add(&mut edges, package, Some(name.into())),
                        Err(()) => add(&mut edges, package, None),
                        Ok(None) => {}
                    }
                }
            }
            "expression_statement" => {
                let Some(expr) = stmt.first() else { continue };
                if let Some(left) = expr.field("left") {
                    if left.field("variable").unwrap_or(left).text() == "@ISA" {
                        add(&mut edges, package, expr.field("right").and_then(parents));
                    }
                } else if matches!(
                    expr.get("function"),
                    "push" | "unshift" | "splice" | "pop" | "shift"
                ) && expr
                    .field("arguments")
                    .is_some_and(|v| v.list().first().is_some_and(|n| n.text() == "@ISA"))
                {
                    add(&mut edges, package, None);
                }
            }
            _ => {}
        }
    }
    edges
}
impl Hierarchy {
    pub(crate) fn collect(docs: &BTreeMap<String, Document>) -> Self {
        let mut h = Self::default();
        for (path, doc) in docs {
            let edges = read(doc);
            for (class, base) in &edges {
                add(&mut h.parent, class, base.clone())
            }
            if !edges.is_empty() {
                h.sources.insert(path.clone(), edges);
            }
        }
        h
    }
    pub(crate) fn changed(&self, path: &str, doc: Option<&Document>) -> bool {
        let now = doc.map(read).unwrap_or_default();
        self.sources
            .get(path)
            .map_or(!now.is_empty(), |old| old != &now)
    }
    pub(crate) fn method<'a>(
        &self,
        idx: &lookup::Lookup<'a>,
        package: &str,
        name: &str,
    ) -> Option<&'a Function> {
        self.resolve(idx, package, name).map(|(f, _)| f)
    }
    pub(crate) fn resolve<'a>(
        &self,
        idx: &lookup::Lookup<'a>,
        package: &str,
        name: &str,
    ) -> Option<(&'a Function, bool)> {
        let (mut class, method) = match name.strip_prefix("SUPER::") {
            Some(method) => (self.parent.get(package)?.as_deref()?, method),
            None => (package, name),
        };
        if method.contains("::") {
            return idx.get(method).map(|f| (f, false));
        }
        let mut visited = BTreeSet::new();
        while visited.insert(class) {
            if let Some(f) = idx.get(&qualify(class, method)) {
                return Some((f, false));
            }
            if let Some(f) = idx.get(&format!("#fluent:{class}::{method}")) {
                return Some((f, true));
            }
            class = self.parent.get(class)?.as_deref()?;
        }
        None
    }
}

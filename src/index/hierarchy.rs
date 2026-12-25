//! Literal single inheritance and explicit C3 linearization.
//! No module is loaded and no class is synthesized from a method name.
use super::*;
use crate::Document;
use std::collections::BTreeSet;

#[derive(Default)]
pub(crate) struct Hierarchy {
    sources: BTreeMap<String, Edges>,
    order: BTreeMap<String, Vec<String>>,
}
type Edges = BTreeMap<String, Option<Vec<String>>>;

pub(crate) fn class_name(name: &str) -> bool {
    name.split("::").all(|part| {
        part.starts_with(|c: char| c.is_alphabetic() || c == '_')
            && part.chars().all(|c| c.is_alphanumeric() || c == '_')
    })
}

fn parents(list: Expr<'_>) -> Option<Vec<String>> {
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
    (!names.is_empty() && names.iter().all(|s| class_name(s)))
        .then(|| names.into_iter().map(String::from).collect())
}
fn add(edges: &mut Edges, package: &str, parent: Option<Vec<String>>) {
    edges
        .entry(package.into())
        .and_modify(|old| *old = None)
        .or_insert(parent);
}
fn read(doc: &Document) -> Edges {
    let mut package = "main";
    let mut edges = Edges::new();
    let mut c3 = BTreeSet::new();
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
            "use_statement" if matches!(stmt.get("module"), "parent" | "base") => {
                add(
                    &mut edges,
                    package,
                    stmt.children().get(1).copied().and_then(parents),
                );
            }
            "use_statement" if stmt.get("module") == "mro" => {
                if stmt.children().get(1).copied().and_then(extension::literal) == Some("c3") {
                    c3.insert(package);
                } else {
                    c3.remove(package);
                }
            }
            "use_statement" => {
                if let Some(p) = objects::provider(stmt) {
                    match p.parent(stmt) {
                        Ok(Some(name)) => add(&mut edges, package, Some(vec![name.into()])),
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
    for (pkg, parents) in &mut edges {
        if parents.as_ref().is_some_and(|v| v.len() > 1) && !c3.contains(pkg.as_str()) {
            *parents = None;
        }
    }
    edges
}

// C3 picks a head only if no other sequence still requires it later.
// Cycles and inconsistent precedence yield no inherited candidates.
fn linearize(
    name: &str,
    edges: &Edges,
    visiting: &mut BTreeSet<String>,
    cache: &mut BTreeMap<String, Vec<String>>,
) -> Option<Vec<String>> {
    if let Some(order) = cache.get(name) {
        return Some(order.clone());
    }
    if visiting.len() >= 128 || !visiting.insert(name.to_owned()) {
        return None;
    }
    let mut result = vec![name.to_owned()];
    if let Some(bases) = edges.get(name) {
        let bases = bases.as_ref()?;
        let mut seqs = vec![];
        for base in bases {
            seqs.push(linearize(base, edges, visiting, cache)?);
        }
        seqs.push(bases.clone());
        while seqs.iter().any(|v| !v.is_empty()) {
            let next = seqs
                .iter()
                .filter_map(|v| v.first())
                .find(|head| !seqs.iter().any(|v| v.iter().skip(1).any(|s| s == *head)))?
                .clone();
            for v in &mut seqs {
                if v.first() == Some(&next) {
                    v.remove(0);
                }
            }
            result.push(next);
        }
    }
    visiting.remove(name);
    cache.insert(name.to_owned(), result.clone());
    Some(result)
}
impl Hierarchy {
    pub(crate) fn collect(docs: &BTreeMap<String, Document>) -> Self {
        let mut h = Self::default();
        let mut all = Edges::new();
        for (path, doc) in docs {
            let edges = read(doc);
            for (class, base) in &edges {
                add(&mut all, class, base.clone())
            }
            if !edges.is_empty() {
                h.sources.insert(path.clone(), edges);
            }
        }
        for name in all.keys() {
            linearize(name, &all, &mut BTreeSet::new(), &mut h.order);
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
    pub(crate) fn method<'a>(
        &self,
        idx: &lookup::Lookup<'a>,
        package: &str,
        name: &str,
    ) -> Option<&'a Function> {
        self.resolve(idx, package, name)
    }
    pub(crate) fn resolve<'a>(
        &self,
        idx: &lookup::Lookup<'a>,
        package: &str,
        name: &str,
    ) -> Option<&'a Function> {
        let parent = name.strip_prefix("SUPER::");
        let method = parent.unwrap_or(name);
        if method.contains("::") {
            return idx.get(method);
        }
        let mut fallback = None;
        for class in self.lineage(package).skip(usize::from(parent.is_some())) {
            if let Some(f) = idx.get(&qualify(class, method)) {
                return Some(f);
            }
            if let Some(f) = idx.get(&format!("#method:{class}::{method}")) {
                // HashBase installs its constructor only if can('new')
                // fails, including the entire inherited lookup.
                if f.generated == Some(Accessor::Constructor) {
                    fallback.get_or_insert(f);
                    continue;
                }
                if f.generated != Some(Accessor::Group)
                    || self.lineage(class).any(generated::group_provider)
                {
                    return Some(f);
                }
            }
        }
        fallback
    }
}

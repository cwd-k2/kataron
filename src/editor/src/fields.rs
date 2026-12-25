//! Source identity for record operations. Only follow explicit bindings,
//! projections and resolved calls. Identical record shapes are unrelated.
use kataron::syntax::{Expr, Part};
use kataron::{Document, Location, Report, Reports, Span, Symbol, Workspace, source, types::Ty};
use std::collections::{HashMap, HashSet};

pub struct FieldSite {
    pub location: Location,
    pub declaration: bool,
}

pub struct FieldGroup {
    pub sites: Vec<FieldSite>,
    pub dynamic: bool,
    pub siblings: HashSet<String>,
}

type Id = usize;
#[derive(Default)]
struct Links {
    ids: HashMap<(String, usize), Id>,
    parents: Vec<Id>,
    fields: Vec<(Id, String, FieldSite)>,
    dynamic: Vec<Id>,
    projections: Vec<(Id, String, Id)>,
    formals: HashMap<(Id, usize), Id>,
    actuals: Vec<(Id, usize, Id)>,
}

impl Links {
    fn id(&mut self, path: &str, start: usize) -> Id {
        *self.ids.entry((path.to_owned(), start)).or_insert_with(|| {
            let id = self.parents.len();
            self.parents.push(id);
            id
        })
    }
    fn root(&mut self, mut i: Id) -> Id {
        while self.parents[i] != i {
            self.parents[i] = self.parents[self.parents[i]];
            i = self.parents[i];
        }
        i
    }
    fn join(&mut self, a: Id, b: Id) -> bool {
        let (a, b) = (self.root(a), self.root(b));
        self.parents[a] = b;
        a != b
    }
    fn field(&mut self, owner: Id, file: &str, span: Span, name: &str, declaration: bool) {
        let location = Location {
            file: file.into(),
            span,
        };
        self.fields.push((
            owner,
            name.into(),
            FieldSite {
                location,
                declaration,
            },
        ));
    }
    fn group(mut self, path: &str, at: usize) -> Option<FieldGroup> {
        let (id, name, _) = self
            .fields
            .iter()
            .find(|(_, _, s)| s.location.file == path && s.location.span.contains(&at))?;
        let (id, name) = (*id, name.clone());
        for (function, position, arg) in std::mem::take(&mut self.actuals) {
            if let Some(&param) = self.formals.get(&(function, position)) {
                self.join(param, arg);
            }
        }
        // Linking two records also links their corresponding subrecords.
        let projections = std::mem::take(&mut self.projections);
        for pass in 0..=128 {
            let mut children = HashMap::new();
            let mut changed = false;
            for (base, field, child) in &projections {
                if let Some(other) = children.insert((self.root(*base), field), *child) {
                    changed |= self.join(other, *child);
                }
            }
            if !changed {
                break;
            }
            if pass == 128 {
                return None;
            }
        }
        let owner = self.root(id);
        let dynamic = std::mem::take(&mut self.dynamic)
            .into_iter()
            .any(|v| self.root(v) == owner);
        let mut sites = vec![];
        let mut siblings = HashSet::new();
        for (base, key, site) in std::mem::take(&mut self.fields) {
            if self.root(base) != owner {
                continue;
            }
            if key == name {
                sites.push(site)
            } else {
                siblings.insert(key);
            }
        }
        Some(FieldGroup {
            sites,
            dynamic,
            siblings,
        })
    }
}

struct Source<'a> {
    path: &'a str,
    doc: &'a Document,
    symbols: HashMap<usize, &'a Symbol>,
    records: HashSet<(usize, usize)>,
}

impl<'a> Source<'a> {
    fn new(path: &'a str, doc: &'a Document, report: &'a Report) -> Self {
        let records = report
            .expressions
            .iter()
            .filter(|(_, t)| matches!(t, Ty::Record(_) | Ty::Open(..)))
            .map(|(s, _)| (s.start, s.end))
            .collect();
        Self {
            path,
            doc,
            symbols: report.symbols.iter().map(|s| (s.span.start, s)).collect(),
            records,
        }
    }
    fn symbol(&self, links: &mut Links, pos: usize) -> Option<Id> {
        let loc = &self.symbols.get(&pos)?.def;
        Some(links.id(&loc.file, loc.span.start))
    }
    fn record(&self, links: &mut Links, n: Expr<'_>) -> Option<Id> {
        let span = n.span();
        match n.kind() {
            "scalar" => self.symbol(links, span.start),
            "variable_declaration" => self.record(links, n.field("variable")?),
            "anonymous_hash_expression" => Some(links.id(self.path, span.start)),
            "hash_element_expression" => Some(links.id(self.path, n.field("key")?.span().start)),
            "parenthesized_expression"
            | "unary_expression"
            | "expression_statement"
            | "return_expression"
                if n.children().len() == 1 =>
            {
                self.record(links, n.first()?)
            }
            _ if self.records.contains(&(span.start, span.end)) => self.symbol(
                links,
                n.field("function")
                    .or_else(|| n.field("method"))?
                    .span()
                    .start,
            ),
            _ => None,
        }
    }
    fn label(&self, links: &mut Links, owner: Id, key: Expr<'_>, decl: bool) -> Option<Id> {
        let Some(name) = source::literal(key).filter(|s| source::identifier(s)) else {
            links.dynamic.push(owner);
            return None;
        };
        let start = key.span().start;
        let inner = start + usize::from(key.text().len() != name.len());
        links.field(owner, self.path, inner..inner + name.len(), name, decl);
        let child = links.id(self.path, start);
        links.projections.push((owner, name.into(), child));
        Some(child)
    }
    fn annotations(&self, links: &mut Links) {
        let Some(c) = self.doc.root().contracts() else {
            return;
        };
        let mut names = vec![];
        self.doc.contract_parts(|span, part| {
            if matches!(part, Part::Name | Part::Brace) {
                names.push(span)
            }
        });
        for (span, _, _) in c.terms.values() {
            let Some(def) = names
                .iter()
                .filter(|s| span.contains(&s.start))
                .find_map(|s| {
                    self.symbols
                        .get(&s.start)
                        .filter(|v| v.declaration && matches!(v.ty, Ty::Record(_) | Ty::Open(..)))
                })
            else {
                continue;
            };
            let mut owners = vec![];
            let mut pending = Some(links.id(self.path, def.span.start));
            for site in names
                .iter()
                .filter(|s| span.contains(&s.start) && s.start > def.span.start)
            {
                let key = &self.doc.text[site.clone()];
                match key {
                    "{" => owners.push(
                        pending
                            .take()
                            .unwrap_or_else(|| links.id(self.path, site.start)),
                    ),
                    "}" => {
                        owners.pop();
                        pending = None;
                    }
                    _ if self.doc.contract_label(site.end) => {
                        let Some(&owner) = owners.last() else {
                            continue;
                        };
                        links.field(owner, self.path, site.clone(), key, true);
                        let child = links.id(self.path, site.start);
                        links.projections.push((owner, key.into(), child));
                        pending = Some(child);
                    }
                    _ => {
                        if let Some(alias) = self.symbol(links, site.start)
                            && let Some(child) = pending.take()
                        {
                            links.join(child, alias);
                        }
                    }
                }
            }
        }
        for s in self
            .symbols
            .values()
            .filter(|s| s.declaration && s.name.starts_with('$'))
        {
            let tail = &self.doc.text[s.span.end..];
            if let Some(t) = tail.trim_start().strip_prefix(':') {
                let pos = self.doc.text.len() - t.trim_start().len();
                if let Some(alias) = self.symbol(links, pos) {
                    let id = links.id(self.path, s.span.start);
                    links.join(id, alias);
                }
            }
        }
    }
    fn collect(&self, links: &mut Links) {
        self.annotations(links);
        let mut pending = vec![(self.doc.root(), None)];
        while let Some((n, mut result)) = pending.pop() {
            match n.kind() {
                "subroutine_declaration_statement" | "anonymous_subroutine_expression" => {
                    result = n
                        .field("name")
                        .and_then(|s| self.symbol(links, s.span().start));
                    if let Some(id) = result {
                        let body = n.field("body");
                        for (i, param) in source::params(n).iter().enumerate() {
                            if let Some(var) = param.child("scalar")
                                && let Some(decl) = self.symbols.get(&var.span().start)
                                && matches!(decl.ty, Ty::Record(_) | Ty::Open(..))
                            {
                                let value = links.id(self.path, decl.span.start);
                                links.formals.insert((id, i), value);
                            }
                        }
                        if let Some(last) = body
                            .and_then(|b| b.children().last().and_then(|v| self.record(links, *v)))
                        {
                            links.join(id, last);
                        }
                        if let Some(ret) = n.header().and_then(|h| h.result.as_ref())
                            && let Some(i) = self.doc.text
                                [n.span().start..body.map_or(n.span().end, |b| b.span().start)]
                                .rfind(ret)
                            && let Some(alias) = self.symbol(links, n.span().start + i)
                        {
                            links.join(id, alias);
                        }
                    }
                }
                "function_call_expression"
                | "ambiguous_function_call_expression"
                | "method_call_expression" => {
                    if let Some(callee) = n.field("function").or_else(|| n.field("method"))
                        && let Some(f) = self.symbol(links, callee.span().start)
                    {
                        let args = n.field("arguments").map_or_else(Vec::new, Expr::list);
                        for (i, arg) in n.field("invocant").into_iter().chain(args).enumerate() {
                            if matches!(
                                arg.kind(),
                                "array" | "hash" | "array_deref_expression" | "map_grep_expression"
                            ) {
                                break;
                            }
                            if let Some(id) = self.record(links, arg) {
                                links.actuals.push((f, i, id));
                            }
                        }
                    }
                }
                "return_expression" => {
                    if let (Some(id), Some(value)) = (result, self.record(links, n)) {
                        links.join(id, value);
                    }
                }
                "assignment_expression" if n.get("operator") == "=" => {
                    if let (Some(l), Some(r)) = (
                        n.field("left").and_then(|v| self.record(links, v)),
                        n.field("right").and_then(|v| self.record(links, v)),
                    ) {
                        if n.get("left").starts_with('$') {
                            links.dynamic.push(l);
                        }
                        links.join(l, r);
                    }
                }
                "anonymous_hash_expression" => {
                    let id = links.id(self.path, n.span().start);
                    let args = n.first().map_or_else(Vec::new, Expr::list);
                    if args.len() % 2 != 0 {
                        links.dynamic.push(id);
                    }
                    for pair in args.as_chunks::<2>().0 {
                        if let Some(field) = self.label(links, id, pair[0], true)
                            && let Some(value) = self.record(links, pair[1])
                        {
                            links.join(field, value);
                        }
                    }
                }
                "hash_element_expression" => {
                    if let (Some(id), Some(key)) = (
                        n.first().and_then(|v| self.record(links, v)),
                        n.field("key"),
                    ) {
                        self.label(links, id, key, false);
                    }
                }
                _ => {}
            }
            pending.extend(n.children().into_iter().map(|v| (v, result)));
        }
    }
}

pub fn field_group(
    workspace: &Workspace,
    reports: &Reports,
    file: &str,
    at: usize,
) -> Option<FieldGroup> {
    let mut links = Links::default();
    for (path, report) in reports {
        Source::new(path, workspace.docs.get(path)?, report).collect(&mut links);
    }
    links.group(file, at)
}

//! A named Perl overload is a late-bound method, not a type relation.
//! A second declaration, removal or computed table can change the winner.
use super::*;

#[derive(Default, PartialEq)]
pub(super) struct Overloads(BTreeMap<String, Option<String>>);

use crate::source::quoted_literal;

fn method(stmt: Expr<'_>) -> Option<&str> {
    let Directive::StringOverload(operator) = DISPATCH.directive(stmt.get("module"))? else {
        return None;
    };
    if stmt.text().starts_with("no") {
        return None;
    }
    let arguments = stmt
        .field("arguments")
        .or_else(|| stmt.children().get(1).copied())?
        .list();
    let (pairs, extra) = arguments.as_chunks::<2>();
    if !extra.is_empty() {
        return None;
    }
    let mut method = None;
    for &[key, value] in pairs {
        if quoted_literal(key)? == operator {
            let name = quoted_literal(value)?;
            if !crate::source::identifier(name) || method.replace(name).is_some() {
                return None;
            }
        }
    }
    method
}

// The interface language accepts only the single modeled literal mapping.
pub(crate) fn declaration(stmt: Expr<'_>) -> bool {
    stmt.children()
        .get(1)
        .is_some_and(|args| args.list().len() == 2)
        && method(stmt).is_some()
}

impl Overloads {
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(super) fn keys(&self) -> impl Iterator<Item = &String> {
        self.0.keys()
    }
    pub(super) fn read(&mut self, pkg: &str, stmt: Expr<'_>) {
        self.insert(pkg, method(stmt).map(String::from));
    }
    fn insert(&mut self, pkg: &str, name: Option<String>) {
        self.0
            .entry(pkg.to_owned())
            .and_modify(|v| *v = None)
            .or_insert(name);
    }
    pub(super) fn merge(&mut self, source: &Self) {
        for (class, name) in &source.0 {
            self.insert(class, name.clone());
        }
    }
    pub(super) fn changed(&self, next: &Self, class: &str) -> bool {
        self.0.get(class) != next.0.get(class)
    }
}

impl Hierarchy {
    pub(crate) fn stringifier<'a>(
        &self,
        idx: &lookup::Lookup<'a>,
        class: &str,
    ) -> Option<Dispatch<'a>> {
        idx.read_class(class);
        let method = self
            .lineage(class)
            .find_map(|owner| {
                idx.read_class(owner);
                self.overloads.0.get(owner)
            })?
            .as_deref()?;
        self.dispatch(idx, class, method)
    }
}

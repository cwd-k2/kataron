//! Lexical and field completions follow the checker's binding and expression sites.
use kataron::{Document, Report, Symbol, types::Ty};
use std::collections::BTreeMap;

pub enum Category {
    Function,
    Field,
    Variable,
    Type,
}
pub struct Completion {
    pub label: String,
    pub category: Category,
    pub detail: Option<String>,
    pub documentation: Option<String>,
}
impl Completion {
    fn symbol(s: &Symbol, category: Category) -> Self {
        Self {
            label: s.name.clone(),
            category,
            detail: Some(s.notation()),
            documentation: None,
        }
    }
}
fn fields(prefix: &str, report: &Report) -> Option<Vec<Completion>> {
    let (before, partial) = prefix.rsplit_once('{')?;
    if !partial
        .trim_start()
        .chars()
        .all(|c| c.is_alphanumeric() || c == '_')
    {
        return None;
    }
    let before = before.trim_end();
    let object = before
        .strip_suffix("->")
        .or_else(|| before.ends_with(['}', ']']).then_some(before))?;
    let end = object.trim_end().len();
    let ty = report
        .expressions
        .iter()
        .filter(|(s, _)| s.end == end)
        .max_by_key(|(s, _)| s.len())
        .map(|(_, t)| t)
        .or_else(|| {
            report
                .symbols
                .iter()
                .find(|s| s.span.end == end)
                .map(|s| &s.ty)
        })?;
    let (Ty::Record(fields) | Ty::Open(fields, _)) = ty else {
        return None;
    };
    let owner = ty.notation();
    let items = fields.iter().map(|(name, (ty, optional))| {
        let detail = if *optional {
            ty.clone().nullable().notation()
        } else {
            ty.notation()
        };
        let mode = if *optional { "Optional" } else { "Required" };
        Completion {
            label: name.clone(),
            category: Category::Field,
            detail: Some(detail),
            documentation: Some(format!("{mode} field of {owner}")),
        }
    });
    Some(items.collect())
}

pub fn complete(doc: &Document, r: &Report, file: &str, at: usize) -> Vec<Completion> {
    if let Some(items) = fields(doc.text[..at].trim_end(), r) {
        return items;
    }
    let mut items = BTreeMap::new();
    let package = doc.package_at(at);
    for s in r
        .package_types
        .get(package)
        .into_iter()
        .flat_map(|p| p.values())
    {
        items.insert(&s.name, Completion::symbol(s, Category::Type));
    }
    for s in r.symbols.iter().filter(|s| s.declaration).filter(|s| {
        (s.span.start <= at || matches!(s.ty, Ty::Fn(_)))
            && r.visible(s, at)
            && (s.name.starts_with(['$', '@', '%']) || doc.package_at(s.span.start) == package)
    }) {
        items.insert(
            &s.name,
            Completion::symbol(
                s,
                if matches!(s.ty, Ty::Fn(_)) {
                    Category::Function
                } else {
                    Category::Variable
                },
            ),
        );
    }
    for s in r.symbols.iter().filter(|s| {
        !s.declaration
            && s.def.file != file
            && matches!(s.ty, Ty::Fn(_))
            && doc.package_at(s.span.start) == package
    }) {
        items
            .entry(&s.name)
            .or_insert_with(|| Completion::symbol(s, Category::Function));
    }
    let mut items = items.into_values().collect::<Vec<_>>();
    let prefix = doc.text[..at].trim_end();
    if prefix.ends_with([':', '<', '|'])
        || prefix
            .rsplit_once(':')
            .is_some_and(|(_, v)| v.trim().chars().all(char::is_alphabetic))
    {
        for t in [
            "Int",
            "Num",
            "Str",
            "Bool",
            "Undef",
            "Any",
            "Void",
            "Never",
            "Tuple",
            "TupleRef",
            "Array",
            "ArrayRef",
            "Hash",
            "HashRef",
            "ScalarRef",
            "Type",
            "Effect",
            "Pure",
            "AnyEffect",
            "Kind",
            "Row",
            "Prop",
        ] {
            items.push(Completion {
                label: t.into(),
                category: Category::Type,
                detail: None,
                documentation: None,
            });
        }
    }
    items
}

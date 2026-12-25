//! Literal imports that install a single parent and fluent hash accessors.
//! The index stores source locations. A getter's value is determined by the
//! receiver, never by assuming a default cannot be overridden by the caller.
use super::*;
use std::sync::LazyLock;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Provider {
    base: String,
    options: Vec<String>,
    accessor: String,
}
static PROVIDERS: LazyLock<BTreeMap<String, Provider>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../definitions/objects.json"))
        .expect("bundled object providers")
});

pub(super) fn provider(stmt: Expr<'_>) -> Option<&'static Provider> {
    PROVIDERS.get(stmt.get("module"))
}
impl Provider {
    pub(super) fn parent<'a>(&self, stmt: Expr<'a>) -> Result<Option<&'a str>, ()> {
        let mut parent = None;
        let mut payload = false;
        for arg in stmt.children().into_iter().skip(1).flat_map(Expr::list) {
            if payload {
                payload = false;
                continue;
            }
            let flags = if arg.kind() == "quoted_word_list" {
                arg.get("content").split_whitespace().collect()
            } else {
                vec![extension::literal(arg).unwrap_or_else(|| {
                    if arg.text().starts_with('-') {
                        arg.text()
                    } else {
                        ""
                    }
                })]
            };
            for flag in flags {
                if self.options.iter().any(|s| s == flag) {
                    payload = flag == "-declare";
                    continue;
                }
                let name = if flag == self.base {
                    stmt.get("module")
                } else {
                    flag
                };
                if !hierarchy::class_name(name) || parent.replace(name).is_some() {
                    return Err(());
                }
            }
        }
        Ok(parent)
    }
}
fn fields(arg: Expr<'_>) -> Option<Vec<(&str, crate::Span)>> {
    match arg.kind() {
        "anonymous_array_expression" => {
            let mut names = vec![];
            for child in arg.first()?.list() {
                if child.kind() == "anonymous_array_expression" {
                    return None;
                }
                names.extend(fields(child)?);
            }
            Some(names)
        }
        "quoted_word_list" => arg.field("content").map(extension::words),
        _ => extension::literal(arg).map(|name| vec![(name, arg.span())]),
    }
}
pub(super) fn binding(path: &str, span: crate::Span) -> Function {
    Function {
        def: Location {
            file: path.into(),
            span,
        },
        demands: Default::default(),
        result_source: None,
        returns_digits: false,
        generated: None,
        instance: None,
        widened: false,
        mutates: Default::default(),
        parameters: vec![],
        minimum: 1,
        annotated: false,
        explicit_effects: false,
        variadic: true,
        sig: Sig {
            implicit_args: true,
            requires: vec![],
            vars: vec![],
            args: vec![],
            ret: Unknown,
            effects: None,
        },
    }
}
pub(super) fn collect(path: &str, root: Expr<'_>, idx: &mut Index) {
    let mut package = "main";
    let mut active = None;
    for stmt in root.children() {
        match stmt.kind() {
            "package_statement" => {
                package = stmt.get("name");
                active = None;
            }
            "use_statement" => {
                if let Some(p) = provider(stmt) {
                    active = p.parent(stmt).ok().flatten().map(|_| p.accessor.as_str());
                }
            }
            "expression_statement" => {
                let Some(install) = active else { continue };
                let Some(call) = stmt.first().filter(|c| c.get("function") == install) else {
                    continue;
                };
                if idx.contains_key(&qualify(package, install)) {
                    continue;
                }
                let Some(arg) = call
                    .field("arguments")
                    .and_then(|a| a.list().first().copied())
                else {
                    continue;
                };
                let Some(attributes) = fields(arg) else {
                    continue;
                };
                if attributes.is_empty()
                    || !attributes.iter().all(|(s, _)| crate::rules::identifier(s))
                {
                    continue;
                }
                // Index only this declaration. Calls with computed names are still checked.
                idx.insert(
                    format!("#install:{path}:{}", call.span().start),
                    binding(path, call.span()),
                );
                for (name, span) in attributes {
                    let mut f = binding(path, span);
                    f.generated = Some(Accessor::Fluent);
                    idx.insert(format!("#method:{package}::{name}"), f);
                }
            }
            _ => {}
        }
    }
}
pub(crate) fn installer(name: &str) -> bool {
    !name.is_empty() && PROVIDERS.values().any(|p| p.accessor == name)
}

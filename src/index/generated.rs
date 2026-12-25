//! Bindings installed by literal imports and class-level accessor builders.
//! Private keys distinguish generated methods from ordinary Perl functions.
use super::*;
use std::sync::LazyLock;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Builders {
    hash_base: Vec<String>,
    accessors: Vec<String>,
    builders: Vec<Builder>,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Builder {
    provider: String,
    methods: Vec<String>,
    names: Names,
}
#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum Names {
    First,
    AfterGroup,
}
static BUILDERS: LazyLock<Builders> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../definitions/builders.json"))
        .expect("accessor builders")
});

fn names(arg: Expr<'_>) -> Vec<(&str, crate::Span)> {
    if arg.kind() == "quoted_word_list" {
        return arg
            .field("content")
            .map(extension::words)
            .unwrap_or_default();
    }
    if arg.kind() == "anonymous_array_expression" {
        return arg
            .first()
            .and_then(|n| n.list().first().copied())
            .map(names)
            .unwrap_or_default();
    }
    extension::literal(arg)
        .map(|s| vec![(s, arg.span())])
        .unwrap_or_default()
}
pub(super) fn collect(path: &str, root: Expr<'_>, idx: &mut Index) {
    for (pkg, n) in root.module_items() {
        let mut insert = |key: String,
                          span: crate::Span,
                          ret: crate::types::Ty,
                          min: usize,
                          kind: Option<Accessor>| {
            let mut f = objects::binding(path, span);
            f.minimum = min;
            f.generated = kind;
            f.sig.ret = ret;
            idx.entry(key).or_insert(f);
        };
        if n.kind() == "use_statement" {
            let module = n.get("module");
            if module == "constant"
                && let Some(arg) = n.children().get(1)
                && let [key, value] = arg.list().as_slice()
                && let Some(name) = extension::literal(*key)
                && crate::rules::identifier(name)
            {
                let result = match value.kind() {
                    "number" if value.text().parse::<i64>().is_ok() => Int,
                    "string_literal" => Str,
                    "boolean" => Bool,
                    _ => continue,
                };
                let class = extension::literal(*value)
                    .filter(|v| hierarchy::class_name(v))
                    .map(|v| Accessor::ClassConstant(v.to_owned()));
                insert(qualify(pkg, name), key.span(), result, 0, class);
            }
            let hash = BUILDERS.hash_base.iter().any(|m| m == module);
            if !hash && !BUILDERS.accessors.iter().any(|m| m == module) {
                continue;
            }
            if hash {
                insert(
                    format!("#method:{pkg}::new"),
                    n.span(),
                    Unknown,
                    1,
                    Some(Accessor::Constructor),
                );
            }
            for (raw, span) in n
                .children()
                .into_iter()
                .skip(1)
                .flat_map(Expr::list)
                .flat_map(names)
            {
                let flag = if hash {
                    raw.chars().next().filter(|c| "-^<>+".contains(*c))
                } else {
                    None
                };
                let name = if flag.is_some() { &raw[1..] } else { raw };
                if !crate::rules::identifier(name) {
                    continue;
                }
                if hash {
                    insert(
                        qualify(pkg, &name.to_ascii_uppercase()),
                        span.clone(),
                        Str,
                        0,
                        Some(Accessor::FieldKey(name.to_owned())),
                    );
                    if flag == Some('-') {
                        insert(
                            format!("#method:{pkg}::set_{name}"),
                            span.clone(),
                            Never,
                            1,
                            Some(Accessor::ReadOnlySetter),
                        );
                    }
                    if matches!(flag, None | Some('>' | '^')) {
                        insert(
                            format!("#method:{pkg}::set_{name}"),
                            span.clone(),
                            Unknown,
                            2,
                            Some(Accessor::Write),
                        );
                    }
                }
                if !matches!(flag, Some('>' | '+')) {
                    let mode = if hash {
                        Accessor::Read
                    } else {
                        Accessor::Property
                    };
                    insert(
                        format!("#method:{pkg}::{name}"),
                        span,
                        Unknown,
                        1,
                        Some(mode),
                    );
                }
            }
        } else if let Some(call) = n
            .first()
            .filter(|c| c.kind() == "method_call_expression" && c.get("invocant") == "__PACKAGE__")
            && let Some(builder) = BUILDERS
                .builders
                .iter()
                .find(|b| b.methods.iter().any(|m| m == call.get("method")))
        {
            let Some(args) = call.field("arguments") else {
                continue;
            };
            let args = args.list();
            let Some((group, rest)) = args.split_first() else {
                continue;
            };
            if extension::literal(*group).is_none() {
                continue;
            }
            let items = match builder.names {
                Names::First => &args[..1],
                Names::AfterGroup => rest,
            };
            for (name, span) in items.iter().copied().flat_map(names) {
                if crate::rules::identifier(name) {
                    // Require the provider to be present in the actual lineage at lookup.
                    insert(
                        format!("#method:{pkg}::{name}"),
                        span,
                        Unknown,
                        1,
                        Some(Accessor::Group(builder.provider.clone())),
                    );
                }
            }
        }
    }
}

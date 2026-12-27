//! Bindings installed by literal imports and class-level accessor builders.
//! Private keys distinguish generated methods from ordinary Perl functions.
use super::providers::{Names, PROVIDERS};
use super::*;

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
fn literal_constant<'a>(path: &str, n: Expr<'a>) -> Option<(&'a str, Function)> {
    let values = n.children().get(1)?.list();
    let [key, value] = values.as_slice() else {
        return None;
    };
    let name = extension::literal(*key).filter(|s| crate::source::identifier(s))?;
    let mut f = objects::binding(path, key.span());
    f.minimum = 0;
    f.sig.ret = match value.kind() {
        "number" if value.text().parse::<i64>().is_ok() => Int,
        "boolean" => Bool,
        _ => {
            let text = extension::literal(*value)?;
            if hierarchy::class_name(text) {
                f.generated = Some(Accessor::ClassConstant(text.to_owned()));
            }
            if crate::source::numeric_literal(text) {
                f.numeric_result = NumericUse::Always;
            }
            Str
        }
    };
    Some((name, f))
}

// Only literal names and a fixed parameter list establish a generated
// binding. A computed name or a list expansion can change its identity.
fn installed_function(
    path: &str,
    pkg: &str,
    call: Expr<'_>,
    builder: &providers::FunctionBuilder,
) -> Option<(String, Function)> {
    let args = call.field("arguments")?.list();
    let key = *args.get(builder.name)?;
    let inputs = *args.get(builder.parameters)?;
    let name = extension::literal(key).filter(|name| crate::source::identifier(name))?;
    if inputs.kind() != "anonymous_array_expression"
        || args[..=builder.name.max(builder.parameters)]
            .iter()
            .any(|&arg| !crate::ir::single_value(arg, |_| false))
    {
        return None;
    }
    let params = inputs.first()?.list();
    if !params
        .iter()
        .all(|v| extension::literal(*v).is_some() || crate::source::identifier(v.text()))
    {
        return None;
    }
    let mut f = objects::binding(path, key.span());
    f.sig.ret = Object(builder.returns.clone());
    f.minimum = params.len();
    f.variadic = false;
    f.sig.implicit_args = false;
    f.sig.args = vec![Any; params.len()];
    Some((qualify(pkg, name), f))
}

pub(super) fn collect(path: &str, root: Expr<'_>, idx: &mut Index) {
    let mut builders: BTreeMap<(&str, &str), &providers::FunctionBuilder> = BTreeMap::new();
    for (pkg, n) in root.module_items() {
        if !builders.is_empty()
            && n.kind() == "expression_statement"
            && let Some(call) = n.first()
            && let Some(builder) = builders.get(&(pkg, call.get("function")))
            && !idx.contains_key(&qualify(pkg, call.get("function")))
            && let Some((key, function)) = installed_function(path, pkg, call, builder)
        {
            idx.entry(key).or_insert(function);
            continue;
        }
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
            if let Some(builder) = PROVIDERS.function_builders.get(module)
                && extension::import_list(n).is_none()
            {
                builders.insert((pkg, builder.declaration.as_str()), builder);
            }
            if module == "constant" {
                if n.text().starts_with("use")
                    && let Some((name, f)) = literal_constant(path, n)
                {
                    idx.entry(qualify(pkg, name)).or_insert(f);
                }
                continue;
            }
            let hash = PROVIDERS.hash_base.iter().any(|m| m == module);
            if !hash && !PROVIDERS.accessors.iter().any(|m| m == module) {
                continue;
            }
            if hash {
                insert(
                    crate::index::MemberKey::Method(pkg, "new").key(),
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
                if !crate::source::identifier(name) {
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
                            crate::index::MemberKey::Method(pkg, &format!("set_{name}")).key(),
                            span.clone(),
                            Never,
                            1,
                            Some(Accessor::ReadOnlySetter),
                        );
                    }
                    if matches!(flag, None | Some('>' | '^')) {
                        insert(
                            crate::index::MemberKey::Method(pkg, &format!("set_{name}")).key(),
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
                        crate::index::MemberKey::Method(pkg, name).key(),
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
            && let Some(builder) = PROVIDERS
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
                if crate::source::identifier(name) {
                    // Require the provider to be present in the actual lineage at lookup.
                    insert(
                        crate::index::MemberKey::Method(pkg, name).key(),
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

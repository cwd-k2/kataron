//! Preserve transformations on each application edge. Do not flatten names
//! until the role's own compositions have been resolved.
use super::*;

#[derive(Default, PartialEq)]
pub(super) struct Application {
    pub role: String,
    pub aliases: BTreeMap<String, String>,
    pub excluded: BTreeSet<String>,
}

fn elements(node: Expr<'_>) -> Vec<Expr<'_>> {
    node.first().map_or_else(Vec::new, Expr::list)
}
fn pairs(node: Expr<'_>) -> Option<Vec<(Expr<'_>, Expr<'_>)>> {
    let node = node.without_hashref_plus();
    if node.kind() != "anonymous_hash_expression" {
        return None;
    }
    let items = elements(node);
    items.len().is_multiple_of(2).then(|| {
        items
            .as_chunks::<2>()
            .0
            .iter()
            .map(|x| (x[0], x[1]))
            .collect()
    })
}
fn names(node: Expr<'_>) -> Option<Vec<String>> {
    if node.kind() == "anonymous_array_expression" {
        return elements(node)
            .into_iter()
            .map(|x| extension::literal(x).map(String::from))
            .collect();
    }
    parents(node)
}
pub(super) fn applications(
    args: Expr<'_>,
    model: &providers::Attributes,
) -> Option<Vec<Application>> {
    let mut result = Vec::<Application>::new();
    let mut options = false;
    for arg in args.list() {
        let arg = arg.without_hashref_plus();
        if arg.kind() != "anonymous_hash_expression" {
            for role in parents(arg)? {
                result.push(Application {
                    role,
                    ..Default::default()
                });
            }
            options = true;
            continue;
        }
        if !options {
            return None;
        }
        options = false;
        let keys = model.role_options.as_ref()?;
        let app = result.last_mut()?;
        let mut seen = BTreeSet::new();
        for (k, v) in pairs(arg)? {
            let key = extension::literal(k).unwrap_or(k.text());
            if !seen.insert(key) {
                return None;
            }
            if key == keys.alias {
                for (a, b) in pairs(v)? {
                    let from = extension::literal(a)?;
                    let to = extension::literal(b)?;
                    if !crate::source::identifier(from)
                        || !crate::source::identifier(to)
                        || app.aliases.insert(from.into(), to.into()).is_some()
                    {
                        return None;
                    }
                }
            } else if key == keys.excludes {
                app.excluded.extend(names(v)?);
            } else {
                return None;
            }
        }
    }
    (!result.is_empty()).then_some(result)
}
pub(super) fn modifier(args: Expr<'_>) -> Option<Vec<String>> {
    let list = args.list();
    let (body, targets) = list.split_last()?;
    if body.kind() != "anonymous_subroutine_expression" || targets.is_empty() {
        return None;
    }
    let mut methods = Vec::new();
    for &target in targets {
        methods.extend(names(target)?);
    }
    Some(methods)
}

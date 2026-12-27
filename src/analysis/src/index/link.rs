//! Link routine declarations and synthesized members in deterministic file order.
use super::*;
pub(crate) fn link<'a>(
    (path, root): (&str, Expr<'_>),
    idx: &mut Index,
    out: &mut Report,
    bound: Bindings<'a>,
    previous: Option<std::sync::Arc<Explicit>>,
    layouts: &std::sync::Arc<classes::Layouts>,
    rules: &'a crate::rules::Rules,
) -> Scope<'a> {
    let Bindings {
        packages,
        items,
        statements,
    } = bound;
    // The scheduler checks source identity. Bind again even for unchanged
    // text, since aliases and imports can change in another file.
    let explicit = previous
        .filter(|prior| prior.packages == packages)
        .unwrap_or_else(|| {
            let annotations =
                Annotations::collect(path, root, &statements, |pkg| packages.get(pkg), &[]);
            std::sync::Arc::new(Explicit {
                packages,
                annotations,
            })
        });
    let Explicit {
        packages,
        annotations,
    } = explicit.as_ref();
    let (mut projected, pending) =
        crate::rules::project(rules, path, &statements, packages, idx, out);
    let mut compositions = Default::default();
    let members = classes::Members {
        path,
        packages,
        layouts,
        annotations,
    }
    .project(&statements, idx, out, &mut projected, &mut compositions);
    for span in pending {
        if projected.insert(span.start) {
            out.emit(span, "Unchecked", "no matching declaration rule");
        }
    }
    let bodies: std::collections::BTreeSet<_> = items
        .iter()
        .filter(|(_, n)| n.field("body").is_some())
        .map(|(pkg, n)| qualify(pkg, n.get("name")))
        .collect();
    let mut replacements = std::collections::BTreeSet::new();
    let mut package = "main";
    for (_, stmt) in &statements {
        if stmt.kind() == "package_statement" {
            package = stmt.get("name");
        }
        if stmt.kind() == "phaser_statement"
            && stmt.text().starts_with("BEGIN")
            && let Some(block) = stmt.child("block")
        {
            for line in block.children() {
                if let Some(call) = line.first().filter(|v| v.kind() == "undef_expression") {
                    let arg = call.first().and_then(|v| v.list().first().copied());
                    if let Some(name) = arg.and_then(|a| a.text().strip_prefix('&')).filter(|s| {
                        s.chars()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | ':'))
                    }) {
                        replacements.insert((qualify(package, name), stmt.span().end));
                    }
                }
            }
        }
    }
    for &(pkg, n) in &items {
        let Some(name) = n.field("name") else {
            continue;
        };
        // Bare forward declarations reserve a name, not a second body.
        if n.field("body").is_none()
            && n.header().is_none()
            && n.child("signature").is_none()
            && bodies.contains(&qualify(pkg, name.text()))
        {
            continue;
        }
        let ps = params(n);
        let mut minimum = ps
            .iter()
            .filter(|p| p.kind() == "mandatory_parameter")
            .count();
        let typed = n.header().is_some();
        let parsed = n.header().map(|_| annotations.signature(n.span().start));
        let mut sig = match parsed {
            Some(Ok(mut sig)) => {
                // A partial contract leaves the other slots open to inference.
                // Only generalize projections when the result is also implicit.
                if sig.ret == Unknown && sig.args.contains(&Unknown) {
                    for (slot, inferred) in sig.args.iter_mut().zip(infer::signature(n, &ps).args) {
                        if *slot == Unknown
                            && let Var(var) = inferred
                        {
                            let mut fresh = var;
                            while sig.vars.contains(&fresh) {
                                fresh.push('_');
                            }
                            sig.vars.push(fresh.clone());
                            *slot = Var(fresh)
                        }
                    }
                }
                if n.field("body").is_none() && n.child("signature").is_none() {
                    minimum = sig.args.len();
                } else if ps.len() != sig.args.len() {
                    out.emit(
                        name.span(),
                        "SignatureArity",
                        format!("{} parameter(s), {} annotated", ps.len(), sig.args.len()),
                    )
                }
                sig
            }
            Some(Err(e)) => {
                out.emit(name.span(), "InvalidSignature", e);
                continue;
            }
            None => infer::signature(n, &ps),
        };
        // Only an implementation has an inferable effect row. Start at
        // the empty set so recursive calls add effects to a least fixed point.
        let explicit_effects = n.header().is_some_and(|h| h.effects.is_some());
        if !explicit_effects && n.field("body").is_some() {
            sig.effects = Some(Default::default());
        }
        let dynamic = n.returns_receiver();
        if dynamic && !n.native_method() && ps.first().and_then(|p| p.child("scalar")).is_none() {
            out.emit(name.span(), "InvalidType", "__CLASS__ requires a receiver");
        }
        if let Some(class) = packages.get(pkg).and_then(|ns| ns.get("__PACKAGE__")) {
            if n.native_method() {
                sig.args.insert(0, class.body.clone());
                minimum += 1;
            } else if let Some(hook) = members.hooks.get(&n.id()) {
                // A role hook runs on the consumer. Retain structural
                // requirements until composition supplies that receiver.
                if !hook.role
                    && hook.receiver.is_some()
                    && let Some(t @ Unknown) = sig.args.first_mut()
                {
                    *t = class.body.clone();
                }
            } else if let Some(receiver) = ps.first().and_then(|p| p.first())
                && let Some(t @ Unknown) = sig.args.first_mut()
                && (typed || layouts.fields(pkg).is_some())
            {
                match receiver.text() {
                    "$self" => *t = class.body.clone(),
                    "$class" => *t = Str,
                    _ => {}
                }
            }
            sig.vars.splice(0..0, class.params.iter().cloned());
        }
        let id = qualify(pkg, name.text());
        let def = Location {
            file: path.into(),
            span: name.span(),
        };
        let implicit = n.child("signature").is_none() && !typed;
        let replace = replacements
            .iter()
            .find(|(key, at)| key == &id && *at < n.span().start)
            .cloned();
        if let Some(key) = &replace {
            replacements.remove(key);
        }
        if let Some(previous) = idx
            .insert(
                id.clone(),
                Function {
                    demands: Default::default(),
                    result_source: None,
                    numeric_result: Default::default(),
                    generated: None,
                    instance: dynamic.then_some(Instance::Invocant),
                    widened: false,
                    mutates: Default::default(),
                    def,
                    parameters: ps
                        .iter()
                        .map(|p| p.first().map_or(String::new(), |v| v.text().into()))
                        .collect(),
                    explicit_effects,
                    sig,
                    minimum,
                    variadic: implicit || ps.last().is_some_and(|p| p.kind() == "slurpy_parameter"),
                    annotated: typed,
                },
            )
            .filter(|_| replace.is_none())
        {
            out.conflicts.insert(previous.def.file);
            out.conflicts.insert(path.into());
            out.emit(
                name.span(),
                "DuplicateDefinition",
                format!("duplicate definition of {id}"),
            )
        }
    }
    objects::collect(path, root, idx);
    generated::collect(path, root, idx);
    Scope {
        sites: items,
        explicit,
        layouts: layouts.clone(),
        hierarchy: Default::default(),
        defaults: Default::default(),
        blocked: out.blocked_imports.clone(),
        attributes: members.attributes,
        compositions,
        projected,
        rules,
    }
}

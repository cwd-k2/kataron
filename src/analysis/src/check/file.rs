//! Walk source statements in order. Package blocks restore lexical state.
//! Only the indexed declaration may publish an update for a given function.
use super::*;
use crate::stdlib::dispatch::{DISPATCH, Directive};

#[derive(Default)]
pub(crate) struct Reads {
    pub shared: BTreeSet<String>,
    pub local: BTreeMap<String, BTreeSet<String>>,
}

pub(crate) fn file(
    path: &str,
    root: Expr<'_>,
    scope: &index::Scope<'_>,
    program: &Program<'_>,
    idx: &Index,
    out: &mut Report,
) -> (Index, Reads) {
    let mut reads = Reads::default();
    let mut updates = Index::new();
    let mut c = Check {
        field_sites: Default::default(),
        layouts: &scope.layouts,
        catalog: crate::stdlib::catalog::Catalog::bundled(),
        annotations: &scope.explicit.annotations,
        path,
        program,
        pkg: "main".into(),
        hierarchy: &scope.hierarchy,
        idx: index::lookup::Lookup::new(idx),
        names: &scope.explicit.packages["main"],
        rules: scope.rules,
        constants: BTreeMap::new(),
        imports: BTreeMap::new(),
        env: Env::new(),
        body: Body::default(),
        out,
        depth: 0,
        unary_sites: Default::default(),
        array_items: BTreeMap::new(),
        given: vec![],
    };
    let mut validated = BTreeSet::new();
    for item in root.children() {
        let scoped = (item.kind() == "package_statement")
            .then(|| item.child("block"))
            .flatten();
        let saved = (item.package_block() || scoped.is_some())
            .then(|| (c.pkg.clone(), c.env.clone(), c.imports.clone()));
        let mut entries = None;
        let stmts = if let Some(block) = scoped {
            c.pkg = item.get("name").into();
            c.names = &scope.explicit.packages[&c.pkg];
            c.imports.clear();
            block.children()
        } else if saved.is_some() {
            item.children()
        } else {
            vec![item]
        };
        for (i, n) in stmts.iter().copied().enumerate() {
            if n.kind() == "expression_statement"
                && let Some(node) = n.first()
            {
                if scope.compositions.contains(&node.span().start) {
                    if validated.insert(c.pkg.clone()) {
                        c.hierarchy
                            .validate_roles(&c.pkg, node.span(), &c.idx, c.out);
                    }
                    if let Some((targets, replaces)) = c.hierarchy.modifier_site(path, &c.pkg, node)
                        && let Some(body) = node.field("arguments").and_then(|a| a.list().pop())
                    {
                        c.check_modifier(body, targets, replaces);
                    }
                    continue;
                }
                let attribute = scope.attributes.get(&node.span().start);
                if c.layouts.is_native(&c.pkg)
                    && let Some(field) = node.native_field()
                {
                    c.declare_field(field, node.field("right"));
                    continue;
                }
                if let Some(attribute) = attribute {
                    c.check_producer(attribute);
                    continue;
                }
            }
            match n.kind() {
                "package_statement" if n.child("block").is_none() => {
                    c.pkg = n.get("name").into();
                    c.names = &scope.explicit.packages[&c.pkg];
                    c.imports.clear();
                }
                "use_statement"
                    if DISPATCH.directive(n.get("module")) == Some(Directive::Constants) =>
                {
                    c.constants(n)
                }
                "use_statement" => c.imports_from(n, scope),
                "subroutine_declaration_statement" => {
                    let Some(name) = n.field("name") else {
                        continue;
                    };
                    let id = qualify(&c.pkg, name.text());
                    let Some(mut f) = idx.get(&id).cloned() else {
                        continue;
                    };
                    let owns = f.def.file == path && f.def.span == name.span();
                    // A public interface can own the indexed signature.
                    // The implementation consumes it even without a call.
                    if !owns {
                        reads.shared.insert(id.clone());
                    }
                    let Some(block) = n.field("body") else {
                        if !owns {
                            continue;
                        }
                        c.symbol(name, Fn(Box::new(f.sig)), f.def, true);
                        continue;
                    };
                    if saved.is_some() {
                        entries.get_or_insert_with(|| c.sibling_entries(&stmts[i..]));
                    }
                    // A top-level routine restores its environment. A nested
                    // sibling group can instead share mutable captures.
                    let isolated = entries.is_none() && owns;
                    if isolated {
                        reads.shared.extend(c.idx.take());
                    }
                    c.routine(n, name, block, &id, &mut f, entries.as_ref());
                    if isolated {
                        reads.local.insert(id.clone(), c.idx.take());
                    }
                    // A duplicate declaration already has a diagnostic. Only the
                    // indexed body may publish a result for this name.
                    if owns {
                        if f.widened {
                            c.out.emit(
                                name.span(),
                                "Unchecked",
                                "inferred result exceeds inference budget",
                            );
                        }
                        updates.insert(id, f);
                    }
                }
                "phaser_statement" if n.text().starts_with("BEGIN") => {
                    if let Some(block) = n.child("block") {
                        // The phase provider owns compile-time declarations and
                        // arbitrary Perl. Follow initializers of visible storage.
                        for stmt in block.children() {
                            if c.initializes_outer(stmt) {
                                c.expr(stmt);
                            }
                        }
                    }
                }
                "phaser_statement" | "use_version_statement" | "pod" | "comment" => {}
                "expression_statement"
                    if n.declaration()
                        || n.first()
                            .is_some_and(|x| scope.projected.contains(&x.span().start)) => {}
                _ => {
                    c.expr(n);
                }
            }
        }
        if let Some((pkg, env, imports)) = saved {
            c.restore_locals(env);
            c.names = &scope.explicit.packages[&pkg];
            c.pkg = pkg;
            c.imports = imports;
        }
    }
    c.finish_collections();
    reads.shared.extend(c.idx.finish());
    (updates, reads)
}

impl Check<'_> {
    /// Use a normal lexical slot so bound checks, captures and shadowing
    /// share the same rules as local variables. The default runs per object.
    fn declare_field(&mut self, field: Expr<'_>, default: Option<Expr<'_>>) {
        let declared = self.annotation(field).or_else(|| {
            self.layouts
                .fields(&self.pkg)?
                .get(field.text().strip_prefix('$')?)
                .map(|(ty, _)| ty.clone())
        });
        let initial = default.map(|v| self.scalar(v));
        if let (Some(want), Some(value), Some(site)) = (&declared, &initial, default) {
            self.check_arg(site, want, value, "field initializer");
        }
        let ty = declared.clone().or(initial).unwrap_or(Unknown);
        self.field_sites.insert(field.span().start);
        self.define(field, declared, ty);
    }

    fn imports_from(&mut self, n: Expr<'_>, scope: &index::Scope<'_>) {
        self.import_instance(n);
        let module = n.get("module");
        let names = match crate::extension::import_list(n) {
            Some(items) => items.into_iter().map(|(name, _)| name).collect::<Vec<_>>(),
            None => {
                self.idx.read_defaults(module);
                scope
                    .defaults
                    .get(module)
                    .map(|names| names.iter().map(String::as_str).collect())
                    .unwrap_or_else(|| self.catalog.defaults(module))
            }
        };
        for name in names
            .into_iter()
            .flat_map(|name| self.catalog.imports(module, name))
        {
            if !scope.blocked.contains(&(n.span().start, name.into())) {
                self.imports.insert(name.into(), qualify(module, name));
            }
        }
    }
}

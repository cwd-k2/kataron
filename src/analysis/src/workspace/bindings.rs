//! Bind type providers in dependency order. Executable declarations are
//! linked separately in file order so that duplicate ownership is stable.
use super::*;
use crate::rules::Rules;

type Bound<'a> = (extension::Libraries, BTreeMap<String, index::Bindings<'a>>);

fn bind<'a>(
    docs: &'a BTreeMap<String, Document>,
    rules: &Rules,
    reports: &mut Reports,
) -> Bound<'a> {
    let mut libraries = extension::Libraries::from_docs(docs);
    let mut bindings = BTreeMap::new();
    extension::populate(
        &mut libraries,
        crate::source::providers(docs),
        rules,
        reports,
        &mut bindings,
    );
    for (path, doc) in docs {
        bindings.entry(path.clone()).or_insert_with(|| {
            index::bind(
                path,
                doc.root(),
                reports.entry(path.clone()).or_default(),
                &libraries,
                rules,
            )
        });
    }

    let mut layouts = index::classes::Layouts::default();
    for (path, bound) in &bindings {
        layouts.collect(path, bound, reports.entry(path.clone()).or_default());
    }
    libraries.layouts = Arc::new(layouts);
    (libraries, bindings)
}

pub(super) fn prepare<'a>(
    docs: &'a BTreeMap<String, Document>,
    base: &Rules,
    reports: &mut Reports,
) -> (Bound<'a>, Option<Rules>) {
    let mut outputs = Reports::new();
    let mut bound = bind(docs, base, &mut outputs);
    let local = base.with_source(docs, reports, &bound.1);
    // A local axiom can activate an alias in an external rule manifest.
    // Only a different type environment invalidates the initial bindings.
    if let Some(rules) = &local
        && !rules.same_imports(base)
    {
        outputs.clear();
        bound = bind(docs, rules, &mut outputs);
    }
    for (path, mut report) in outputs {
        if let Some(prior) = reports.remove(&path) {
            report.issues.splice(..0, prior.issues);
        }
        reports.insert(path, report);
    }
    (bound, local)
}

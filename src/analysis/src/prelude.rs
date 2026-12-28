//! Bootstrap public type names before parsing signatures. Reading these
//! facts must never depend on the linked table of callable declarations.
use crate::syntax::literal_rules::{self, Clause};
use std::{collections::BTreeSet, sync::LazyLock};

pub(crate) static CLAUSES: LazyLock<Result<Vec<Clause<'static>>, String>> =
    LazyLock::new(|| literal_rules::collect(kataron_models::STANDARD_RULES));

// Signatures need the public vocabulary before the call table can be linked.
pub(crate) static NOMINALS: LazyLock<BTreeSet<&'static str>> = LazyLock::new(|| {
    let mut names = BTreeSet::new();
    for clause in CLAUSES.as_ref().into_iter().flatten() {
        if let ["nominal", types @ ..] = clause.head.as_slice() {
            for &name in types {
                if name.split("::").all(crate::source::identifier) {
                    names.insert(name);
                }
            }
        }
    }
    names
});

pub(crate) static OPERATORS: LazyLock<crate::types::reduction::Operators> =
    LazyLock::new(|| crate::extension::STANDARD.operators());

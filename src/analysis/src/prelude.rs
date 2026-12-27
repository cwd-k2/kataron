//! Bootstrap public type names before parsing signatures. Reading these
//! facts must never depend on the linked table of callable declarations.
use crate::syntax::literal_rules::{self, Clause};
use std::{collections::BTreeSet, sync::LazyLock};

pub(crate) static CLAUSES: LazyLock<Vec<Clause>> = LazyLock::new(|| {
    literal_rules::collect(kataron_models::STANDARD_RULES).expect("invalid standard clauses")
});

// Signatures need the public vocabulary before the call table can be linked.
pub(crate) static NOMINALS: LazyLock<BTreeSet<&'static str>> = LazyLock::new(|| {
    let mut names = BTreeSet::new();
    for clause in CLAUSES.iter() {
        if let ["nominal", types @ ..] = clause.head.as_slice() {
            for &name in types {
                assert!(
                    name.split("::").all(crate::source::identifier) && names.insert(name),
                    "invalid nominal {name}"
                );
            }
        }
    }
    names
});

pub(crate) static OPERATORS: LazyLock<crate::typeops::Operators> = LazyLock::new(|| {
    crate::rules::bundled_operators(kataron_models::TYPE_OPERATORS)
        .expect("invalid bundled type operators")
});

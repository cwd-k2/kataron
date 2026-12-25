//! Export a proof only when its inputs and operation can be matched
//! against the live CV. Types come from the final analysis, never a second
//! expression evaluator. No caller-provided assumptions cross this boundary.
mod emit;
mod filter;
mod generate;
pub use generate::materialize;
mod ops;
mod schema;
mod witness;

use crate::{
    Document, Reports,
    index::{self, Index},
};
use std::collections::BTreeMap;

#[derive(Debug, serde::Serialize)]
pub struct RuntimeProof {
    pub file: String,
    pub function: String,
    pub shape: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pads: Vec<Local>,
}

/// Source identity and the initializer's inferred type. Perl supplies the
/// actual PAD offset only after matching every instruction in the body.
#[derive(Debug, serde::Serialize)]
pub struct Local {
    pub name: String,
    pub start: usize,
    pub inferred: String,
    pub declared: Option<String>,
}

pub(crate) fn collect(
    docs: &BTreeMap<String, Document>,
    reports: &Reports,
    functions: &Index,
    programs: &BTreeMap<&String, crate::ir::Program<'_>>,
) -> Vec<RuntimeProof> {
    if reports
        .values()
        .any(|r| r.issues.iter().any(|d| d.code != "Unchecked"))
    {
        return vec![];
    }
    let mut proofs = Vec::new();
    for (file, doc) in docs {
        if crate::source::is_interface(file) {
            continue;
        }
        let report = &reports[file];
        let facts = witness::Facts::new(report, file, &programs[file]);
        for (pkg, sub) in index::declarations(doc.root()) {
            let Some(name) = sub.field("name") else {
                continue;
            };
            let function = index::qualify(pkg, name.text());
            let Some(f) = functions.get(&function) else {
                continue;
            };
            if f.def.file != *file || f.def.span != name.span() {
                continue;
            }
            let span = sub.span();
            let i = report.issues.partition_point(|d| d.span.start < span.start);
            if report
                .issues
                .get(i)
                .is_some_and(|d| d.span.start < span.end)
            {
                continue;
            }
            if let Some((shape, pads)) = facts.encode(f, sub) {
                proofs.push(RuntimeProof {
                    file: file.clone(),
                    function,
                    shape,
                    pads,
                });
            }
        }
    }
    proofs
}

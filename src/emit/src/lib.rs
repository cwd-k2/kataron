//! Export a proof only when its inputs and operation can be matched
//! against the live CV. Types come from the final analysis, never a second
//! expression evaluator. No caller-provided assumptions cross this boundary.
mod edits;
mod emit;
mod filter;
mod generate;
pub use generate::materialize;
mod ops;
mod schema;
mod witness;

pub use emit::{emit_checked_perl, emit_native_perl};
pub use filter::{Backend, Filter, Mode};
use kataron::{Reports, Workspace, workspace::Checked};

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

pub fn analyze_runtime(ws: &Workspace) -> (Reports, Vec<RuntimeProof>) {
    ws.analyze_with(collect)
}

fn collect(checked: &Checked<'_>) -> Vec<RuntimeProof> {
    let reports = checked.reports;
    if reports
        .values()
        .any(|r| r.issues().iter().any(|d| d.code != "Unchecked"))
    {
        return vec![];
    }
    let mut proofs = Vec::new();
    for file in checked.docs.keys() {
        if kataron::source::is_interface(file) {
            continue;
        }
        let report = &reports[file];
        let facts = witness::Facts::new(report, file, checked.program(file));
        for routine in checked.routines(file) {
            let span = routine.site.span();
            let i = report
                .issues()
                .partition_point(|d| d.span.start < span.start);
            if report
                .issues()
                .get(i)
                .is_some_and(|d| d.span.start < span.end)
            {
                continue;
            }
            if let Some((shape, pads)) = facts.encode(&routine) {
                proofs.push(RuntimeProof {
                    file: file.clone(),
                    function: routine.name,
                    shape,
                    pads,
                });
            }
        }
    }
    proofs
}

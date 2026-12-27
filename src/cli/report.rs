//! Render analysis results without changing the underlying diagnostics.
use super::{
    baseline::{Finding, Statements},
    options::Display,
    policy::{Outcome, Policy},
};
use kataron::{Reports, Workspace};
use serde_json::json;
use std::path::Path;

pub(super) fn write(
    ws: &Workspace,
    reports: Reports,
    display: Display,
    proofs: Option<Vec<kataron_emit::RuntimeProof>>,
    mut policy: Policy,
    root: &Path,
) -> u8 {
    let runtime = proofs.is_some();
    let Display {
        baseline_moves,
        json,
        verbose,
        types,
        explain,
    } = display;
    let mut traces = vec![];
    let mut symbols = vec![];
    let mut errors = 0;
    let mut unchecked = 0;
    let mut records = vec![];
    let mut existing = 0;
    let incomplete = reports.values().any(|r| !r.inference_complete());
    for (path, report) in reports {
        if verbose {
            for name in report.compiled() {
                eprintln!("{path}: {name} [Perl OP/PAD]");
            }
        }
        let doc = &ws.docs[&path];
        if types {
            let mut declarations = report
                .symbols()
                .iter()
                .filter(|s| s.declaration)
                .collect::<Vec<_>>();
            declarations.sort_by_key(|s| s.span.start);
            for s in declarations {
                let (line, col) = doc.position(s.span.start);
                if json {
                    let mut entry = json!({"file":path,"line":line+1,"column":col+1,"name":s.name,"type":s.notation()});
                    if let Some(uses) = report.guarded_uses_at(s.span.start) {
                        entry["guardedUses"] = json!(uses);
                    }
                    if let Some(req) = report.requirements_at(s.span.start) {
                        entry["requiresCalls"] = json!(req);
                    }
                    if let Some(path) = report.result_path_at(s.span.start) {
                        entry["resultPath"] = json!(path);
                    }
                    if let Some(class) = report.dispatch_at(s.span.start) {
                        entry["dispatchClass"] = json!(class);
                    }
                    symbols.push(entry)
                } else {
                    println!(
                        "{path}:{}:{} {}: {}",
                        line + 1,
                        col + 1,
                        s.name,
                        s.notation()
                    );
                    if explain {
                        if let Some(path) = report.result_path_at(s.span.start) {
                            println!("    result path: {path}");
                        }
                        if let Some(class) = report.dispatch_at(s.span.start) {
                            println!("    dispatch class: {class}");
                        }
                        if let Some(req) = report.requirements_at(s.span.start) {
                            println!(
                                "    requires calls: {}",
                                req.iter()
                                    .map(String::as_str)
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            );
                        }
                        if let Some(uses) = report.guarded_uses_at(s.span.start) {
                            println!(
                                "    guarded uses: {}",
                                uses.iter()
                                    .map(String::as_str)
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            );
                        }
                    }
                }
            }
        }
        if explain {
            for evidence in report.evidence() {
                let (line, col) = doc.position(evidence.span.start);
                if json {
                    traces.push(json!({"file":path,"line":line+1,"column":col+1,"goal":evidence.goal,"steps":evidence.steps}))
                } else {
                    println!(
                        "{path}:{}:{} {} [{}]",
                        line + 1,
                        col + 1,
                        evidence.goal,
                        evidence
                            .steps
                            .iter()
                            .filter_map(|s| s.rule.as_deref())
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                }
            }
        }
        let statements =
            (baseline_moves && !report.issues().is_empty()).then(|| Statements::index(doc));
        for d in report.issues() {
            let finding = Finding::new(&path, doc, d, statements.as_ref());
            let outcome = policy.classify(&finding, d.span.start, report.inference_complete());
            if finding.unchecked() {
                unchecked += 1;
            }
            match outcome {
                Outcome::Error => errors += 1,
                Outcome::Existing => existing += 1,
                Outcome::Hint => {}
            }
            if outcome != Outcome::Error && !json && !verbose {
                continue;
            }
            let origin = || {
                report.origin(d).and_then(|s| {
                    let (l, c) = ws.docs.get(&s.def.file)?.position(s.def.span.start);
                    Some(format!(
                        "{}:{}:{} {}: {}",
                        s.def.file,
                        l + 1,
                        c + 1,
                        s.name,
                        s.notation()
                    ))
                })
            };
            if json {
                let mut record = json!(finding);
                record["severity"] = json!(if outcome == Outcome::Error {
                    "error"
                } else {
                    "hint"
                });
                if outcome == Outcome::Existing {
                    record["existing"] = json!(true);
                }
                if let Some(src) = origin() {
                    record["origin"] = json!(src);
                }
                records.push(record);
            } else {
                let prefix = if outcome == Outcome::Existing {
                    "[existing] "
                } else {
                    ""
                };
                let message = format!(
                    "{prefix}{path}:{}:{} [{}] {}",
                    finding.line, finding.column, d.code, d.message
                );
                if runtime {
                    eprintln!("{message}")
                } else {
                    println!("{message}");
                    if explain && let Some(src) = origin() {
                        println!("    declared at {src}")
                    }
                }
            }
        }
    }
    if json {
        let mut output = json!({"root":root,"files":ws.docs.len(),"errors":errors,"unchecked":unchecked,"diagnostics":records});
        if baseline_moves {
            output["baselineMoves"] = json!(true);
        }
        if existing > 0 {
            output["existing"] = json!(existing);
        }
        if incomplete {
            output["inferenceComplete"] = json!(false);
        }
        if explain {
            output["evidence"] = traces.into()
        }
        if types {
            output["types"] = symbols.into()
        }
        println!("{output}")
    } else if verbose || unchecked > 0 || existing > 0 {
        let suffix = if existing > 0 {
            format!(", {existing} existing")
        } else {
            String::new()
        };
        eprintln!(
            "{} files, {errors} errors, {unchecked} unchecked{suffix}",
            ws.docs.len()
        );
    }
    if let Some(proofs) = proofs
        && errors == 0
    {
        println!("{}", json!({"version":2,"functions":proofs}));
    }
    u8::from(errors != 0)
}

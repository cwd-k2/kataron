//! Render analysis results and apply the CLI exit status policy.
use super::options::Display;
use kataron::Workspace;
use serde_json::json;

pub(super) fn write(ws: &Workspace, display: Display, runtime: bool) -> Result<u8, String> {
    let Display {
        strict,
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
    let (reports, proofs) = if runtime {
        kataron_emit::analyze_runtime(ws)
    } else {
        (ws.analyze(), vec![])
    };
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
        for d in report.issues() {
            let origin = report.origin(d).and_then(|s| {
                let (l, c) = ws.docs.get(&s.def.file)?.position(s.def.span.start);
                Some(format!(
                    "{}:{}:{} {}: {}",
                    s.def.file,
                    l + 1,
                    c + 1,
                    s.name,
                    s.notation()
                ))
            });
            let hint = d.code == "Unchecked";
            if hint {
                unchecked += 1
            }
            if !hint || strict {
                errors += 1
            }
            let (line, col) = doc.position(d.span.start);
            let (end, ec) = doc.position(d.span.end);
            if json {
                records.push(json!({"file":path,"line":line+1,"column":col+1,"endLine":end+1,"endColumn":ec+1,"code":d.code,"message":d.message,"severity":if hint&&!strict{"hint"}else{"error"}}));
                if let Some(src) = origin {
                    records.last_mut().unwrap()["origin"] = json!(src)
                }
            } else if !hint || strict || verbose {
                let message = format!(
                    "{}:{}:{} [{}] {}",
                    path,
                    line + 1,
                    col + 1,
                    d.code,
                    d.message
                );
                if runtime {
                    eprintln!("{message}")
                } else {
                    println!("{message}");
                    if explain && let Some(src) = origin {
                        println!("    declared at {src}")
                    }
                }
            }
        }
    }
    if json {
        let mut output = json!({"files":ws.docs.len(),"errors":errors,"unchecked":unchecked,"diagnostics":records});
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
    } else if verbose || unchecked > 0 {
        eprintln!(
            "{} files, {errors} errors, {unchecked} unchecked",
            ws.docs.len()
        )
    }
    if runtime && errors == 0 {
        println!("{}", json!({"version":2,"functions":proofs}));
    }
    Ok(u8::from(errors != 0))
}

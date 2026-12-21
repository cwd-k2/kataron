use serde_json::json;
use std::{path::PathBuf, process::ExitCode};
use typist::{
    Workspace,
    rules::{MANIFEST, Rules},
    workspace::default_root,
};
fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("typist-check: {e}");
            ExitCode::from(2)
        }
    }
}
fn run() -> Result<u8, String> {
    let (mut strict, mut json, mut verbose) = (false, false, false);
    let mut paths = vec![];
    let mut rule_paths = Vec::<PathBuf>::new();
    let mut project_rules = true;
    let mut argv = std::env::args().skip(1);
    let mut options = true;
    while let Some(arg) = argv.next() {
        if !options {
            paths.push(PathBuf::from(arg));
            continue;
        }
        match arg.as_str() {
            "--help" | "-h" => {
                println!(
                    "typist-check [--json] [--strict] [--verbose] [--root DIR] [--rules FILE] [--no-project-rules] [FILE|DIR ...]"
                );
                return Ok(0);
            }
            "--version" => {
                println!("typist-check {}", env!("CARGO_PKG_VERSION"));
                return Ok(0);
            }
            "--" => options = false,
            "--strict" => strict = true,
            "--rules" => rule_paths.push(argv.next().ok_or("--rules needs a manifest")?.into()),
            "--no-project-rules" => project_rules = false,
            "--json" => json = true,
            "--verbose" => verbose = true,
            "--no-color" => {}
            "--root" => paths.push(PathBuf::from(
                argv.next().ok_or("--root needs a directory")?,
            )),
            _ if arg.starts_with('-') => return Err(format!("unknown option {arg}")),
            _ => paths.push(PathBuf::from(arg)),
        }
    }
    if paths.is_empty() {
        paths.push(default_root())
    }
    let mut ws = Workspace::default();
    let manifest = PathBuf::from(MANIFEST);
    if project_rules && manifest.try_exists().map_err(|e| e.to_string())? {
        rule_paths.push(manifest)
    }
    let paths_ref = rule_paths.iter().map(|p| p.as_path()).collect::<Vec<_>>();
    ws.set_rules(Rules::from_files(&paths_ref)?);
    for p in paths {
        ws.load(&p).map_err(|e| format!("{}: {e}", p.display()))?
    }
    let mut errors = 0;
    let mut unchecked = 0;
    let mut records = vec![];
    for (path, report) in ws.analyze() {
        let doc = &ws.docs[&path];
        for d in report.issues {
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
                records.push(json!({"file":path,"line":line+1,"column":col+1,"endLine":end+1,"endColumn":ec+1,"code":d.code,"message":d.message,"severity":if hint&&!strict{"hint"}else{"error"}}))
            } else if !hint || strict || verbose {
                println!(
                    "{}:{}:{} [{}] {}",
                    path,
                    line + 1,
                    col + 1,
                    d.code,
                    d.message
                )
            }
        }
    }
    if json {
        println!(
            "{}",
            json!({"files":ws.docs.len(),"errors":errors,"unchecked":unchecked,"diagnostics":records})
        )
    } else if verbose || unchecked > 0 {
        eprintln!(
            "{} files, {errors} errors, {unchecked} unchecked",
            ws.docs.len()
        )
    }
    Ok(u8::from(errors != 0))
}

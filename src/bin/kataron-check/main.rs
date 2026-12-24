mod proof;
use kataron::{
    Workspace,
    rules::{MANIFEST, Rules},
    workspace::default_root,
};
use proof::Action;
use serde_json::json;
use std::{path::PathBuf, process::ExitCode};
fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("kataron-check: {e}");
            ExitCode::from(2)
        }
    }
}
fn run() -> Result<u8, String> {
    let (mut strict, mut json, mut verbose) = (false, false, false);
    let mut paths = vec![];
    let mut rule_paths = Vec::<PathBuf>::new();
    let mut project_rules = true;
    let mut action = None;
    let mut runtime = false;
    let mut perl_ops = None;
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
                    "kataron-check [--json | --runtime-proofs] [--strict] [--verbose] [--root DIR] [--rules FILE] [--perl-ops FILE] [--no-project-rules] [--prove | --verify PROOF.json] [FILE|DIR ...]"
                );
                return Ok(0);
            }
            "--version" => {
                println!("kataron-check {}", env!("CARGO_PKG_VERSION"));
                return Ok(0);
            }
            "--" => options = false,
            "--prove" | "--verify" if action.is_some() => {
                return Err("choose one proof action".into());
            }
            "--prove" => action = Some(Action::Prove),
            "--verify" => {
                action = Some(Action::Verify(
                    argv.next().ok_or("--verify needs a proof file")?.into(),
                ))
            }
            "--perl-ops" => perl_ops = Some(argv.next().ok_or("--perl-ops needs an input file")?),
            "--runtime-proofs" => runtime = true,
            "--strict" => strict = true,
            "--rules" => rule_paths.push(argv.next().ok_or("--rules needs a manifest")?.into()),
            "--no-project-rules" => project_rules = false,
            "--json" => json = true,
            "--verbose" => verbose = true,
            "--root" => paths.push(PathBuf::from(
                argv.next().ok_or("--root needs a directory")?,
            )),
            _ if arg.starts_with('-') => return Err(format!("unknown option {arg}")),
            _ => paths.push(PathBuf::from(arg)),
        }
    }

    if runtime && (json || action.is_some() || paths.is_empty()) {
        return Err("--runtime-proofs requires source paths and its own output stream".into());
    }
    let mut ws = Workspace::default();
    if let Some(input) = perl_ops {
        if action.is_some() || paths.is_empty() {
            return Err("--perl-ops requires source files in check mode".into());
        }
        let bytes = std::fs::read(&input).map_err(|e| format!("{input}: {e}"))?;
        ws.load_perl_ops(&bytes)?;
    }
    let manifest = PathBuf::from(MANIFEST);
    if project_rules && manifest.try_exists().map_err(|e| e.to_string())? {
        rule_paths.push(manifest)
    }
    let paths_ref = rule_paths.iter().map(|p| p.as_path()).collect::<Vec<_>>();
    if let Some(request) = action.as_ref().filter(|_| paths.is_empty()) {
        return request.project(&paths_ref);
    }
    let rules = Rules::from_files(&paths_ref)?;
    if paths.is_empty() {
        paths.push(default_root())
    }
    ws.set_rules(rules);
    for p in paths {
        ws.load(&p).map_err(|e| format!("{}: {e}", p.display()))?
    }
    if let Some(request) = action {
        return request.sources(&ws, strict);
    }
    let mut errors = 0;
    let mut unchecked = 0;
    let mut records = vec![];
    let (reports, proofs) = if runtime {
        ws.analyze_runtime()
    } else {
        (ws.analyze(), vec![])
    };
    for (path, report) in reports {
        if verbose {
            for name in &report.compiled {
                eprintln!("{path}: {name} [Perl OP/PAD]");
            }
        }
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
                    println!("{message}")
                }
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
    if runtime && errors == 0 {
        println!("{}", json!({"version":2,"functions":proofs}));
    }
    Ok(u8::from(errors != 0))
}

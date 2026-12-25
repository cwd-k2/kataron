mod execute;
mod proof;
use kataron::{
    Workspace,
    rules::{MANIFEST, Rules},
    workspace::{PerlPath, default_root},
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
    if std::env::args().nth(1).as_deref() == Some("--perl-filter") {
        let src = std::io::read_to_string(std::io::stdin()).map_err(|e| e.to_string())?;
        let args = std::env::args().skip(2).collect::<Vec<_>>();
        let mut ws = Workspace::default();
        let manifest = std::path::Path::new(MANIFEST);
        if manifest.is_file() {
            ws.set_rules(Rules::load(manifest)?);
        }
        print!("{}", ws.emit_filter(&args, &src)?);
        return Ok(0);
    }
    let (mut strict, mut json, mut verbose) = (false, false, false);
    let mut paths = vec![];
    let mut include = vec![];
    let mut types = false;
    let mut explain = false;
    let mut stdin = false;
    let mut root = None;
    let mut rule_paths = Vec::<PathBuf>::new();
    let mut project_rules = true;
    let mut action = None;
    let mut runtime = false;
    let mut native = false;
    let mut runtime_only = false;
    let mut executable = None;
    let mut program_args = vec![];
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
                    "kataron-check [--json | --runtime-proofs | --emit-perl | --run | --materialize | --format] [--native] [--runtime-only] [--explain] [--strict] [--verbose] [--types] [-I DIR] [--root DIR] [--rules FILE] [--perl-ops FILE] [--no-project-rules] [--prove | --verify PROOF.json] [FILE|DIR|- ...] [-- PROGRAM_ARGS...]"
                );
                return Ok(0);
            }
            "--version" => {
                println!("kataron-check {}", env!("CARGO_PKG_VERSION"));
                return Ok(0);
            }
            "--" if executable.as_deref() == Some("--run")
                && (stdin || paths.iter().any(|p| p.is_file())) =>
            {
                program_args.extend(argv);
                break;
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
            "--explain" => explain = true,
            "--emit-perl" | "--run" | "--materialize" | "--format" if executable.is_none() => {
                executable = Some(arg)
            }
            "--runtime-proofs" => runtime = true,
            "--types" => types = true,
            "-" if !stdin => stdin = true,
            "--strict" => strict = true,
            "--rules" => rule_paths.push(argv.next().ok_or("--rules needs a manifest")?.into()),
            "-I" => include.push(
                argv.next()
                    .filter(|s| !s.is_empty())
                    .ok_or("-I needs a directory")?,
            ),
            _ if arg.starts_with("-I") => include.push(arg[2..].to_owned()),
            "--no-project-rules" => project_rules = false,
            "--json" => json = true,
            "--native" => native = true,
            "--runtime-only" => runtime_only = true,
            "--verbose" => verbose = true,
            "--root" if root.is_none() => {
                let dir = PathBuf::from(argv.next().ok_or("--root needs a directory")?);
                if !dir.is_dir() {
                    return Err("--root needs a directory".into());
                }
                paths.push(dir.clone());
                root = Some(dir);
            }
            _ if arg.starts_with('-') => return Err(format!("unknown option {arg}")),
            _ => paths.push(PathBuf::from(arg)),
        }
    }

    if (native || runtime_only) && !matches!(executable.as_deref(), Some("--run" | "--emit-perl"))
        || runtime_only && (!native || strict)
    {
        return Err("--native requires --run or --emit-perl, --runtime-only requires --native without --strict".into());
    }
    if explain && (runtime || executable.is_some() || action.is_some() || perl_ops.is_some()) {
        return Err("--explain requires static check mode".into());
    }
    if executable.is_some()
        && (json
            || runtime
            || types
            || action.is_some()
            || perl_ops.is_some()
            || paths.len() + usize::from(stdin) != 1 + usize::from(root.is_some())
            || paths
                .iter()
                .any(|p| !p.is_file() && Some(p) != root.as_ref()))
    {
        return Err("execution or Perl output requires a single source file or -".into());
    }
    if (types || stdin) && (action.is_some() || runtime || perl_ops.is_some()) {
        return Err("--types and - require static check mode".into());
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
    let entry = paths
        .iter()
        .find(|p| p.is_file())
        .and_then(|p| p.canonicalize().ok())
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "<stdin>".into());
    let base = root.unwrap_or_else(default_root);
    let manifest = base.join(MANIFEST);
    if project_rules && manifest.try_exists().map_err(|e| e.to_string())? {
        rule_paths.push(manifest)
    }
    let paths_ref = rule_paths.iter().map(|p| p.as_path()).collect::<Vec<_>>();
    if let Some(request) = action.as_ref().filter(|_| paths.is_empty()) {
        return request.project(&paths_ref);
    }
    let rules = Rules::from_files(&paths_ref)?;
    if paths.is_empty() && !stdin {
        paths.push(default_root())
    }
    ws.set_rules(rules);
    let isolated =
        runtime_only || matches!(executable.as_deref(), Some("--materialize" | "--format"));
    for p in paths {
        if isolated && p.is_file() {
            p.canonicalize().and_then(|file| ws.read_file(&file))
        } else {
            ws.load(&p)
        }
        .map_err(|e| format!("{}: {e}", p.display()))?
    }
    if stdin {
        ws.insert(
            "<stdin>",
            std::io::read_to_string(std::io::stdin()).map_err(|e| e.to_string())?,
        )
    }
    if !isolated
        && ws
            .docs
            .values()
            .any(|d| d.provider_imports().next().is_some())
    {
        ws.load_installed(&PerlPath::discover(&include), &base)
            .map_err(|e| e.to_string())?;
    }
    if let Some(request) = action {
        return request.sources(&ws, strict);
    }
    if let Some(execute) = executable {
        let file = &entry;
        if !ws.docs.contains_key(file) {
            return Err("entry point missing".into());
        }
        if ws.docs[file].recoded() {
            return Err("Perl output requires a UTF-8 source file, including documentation".into());
        }
        if execute == "--format" {
            print!("{}", ws.docs[file].formatted());
            return Ok(0);
        }
        if execute == "--materialize" && kataron::source::is_interface(file) {
            return Err("a .pt interface cannot be materialized".into());
        }
        if execute == "--materialize" {
            print!("{}", ws.docs[file].materialize()?);
            return Ok(0);
        }
        let src = if native {
            ws.emit_native_perl(file, strict, runtime_only)?
        } else {
            ws.emit_checked_perl(file, strict)?
        };
        if execute == "--emit-perl" {
            print!("{src}");
            return Ok(0);
        }
        return execute::run(file, &src, &include, &program_args);
    }
    let mut traces = vec![];
    let mut symbols = vec![];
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
        if types {
            let mut declarations = report
                .symbols
                .iter()
                .filter(|s| s.declaration)
                .collect::<Vec<_>>();
            declarations.sort_by_key(|s| s.span.start);
            for s in declarations {
                let (line, col) = doc.position(s.span.start);
                if json {
                    let mut entry = json!({"file":path,"line":line+1,"column":col+1,"name":s.name,"type":s.notation()});
                    if let Some(uses) = report.guarded_uses.get(&s.span.start) {
                        entry["guardedUses"] = json!(uses);
                    }
                    if let Some(req) = report.requirements.get(&s.span.start) {
                        entry["requiresCalls"] = json!(req);
                    }
                    if let Some(path) = report.result_paths.get(&s.span.start) {
                        entry["resultPath"] = json!(path);
                    }
                    if let Some(class) = report.dispatch.get(&s.span.start) {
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
                        if let Some(path) = report.result_paths.get(&s.span.start) {
                            println!("    result path: {path}");
                        }
                        if let Some(class) = report.dispatch.get(&s.span.start) {
                            println!("    dispatch class: {class}");
                        }
                        if let Some(req) = report.requirements.get(&s.span.start) {
                            println!(
                                "    requires calls: {}",
                                req.iter().cloned().collect::<Vec<_>>().join(", ")
                            );
                        }
                        if let Some(uses) = report.guarded_uses.get(&s.span.start) {
                            println!(
                                "    guarded uses: {}",
                                uses.iter().cloned().collect::<Vec<_>>().join(", ")
                            );
                        }
                    }
                }
            }
        }
        if explain {
            for evidence in &report.evidence {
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
        for d in &report.issues {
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
                    if explain {
                        if let Some(src) = origin {
                            println!("    declared at {src}")
                        }
                    }
                }
            }
        }
    }
    if json {
        let mut output = json!({"files":ws.docs.len(),"errors":errors,"unchecked":unchecked,"diagnostics":records});
        if explain {
            output["evidence"] = json!(traces)
        }
        if types {
            output["types"] = json!(symbols)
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

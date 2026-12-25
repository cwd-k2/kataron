mod execute;
mod proof;
use kataron::{
    Workspace,
    rules::{MANIFEST, Rules},
    workspace::{PerlPath, default_root},
};
mod options;
mod report;
use options::{Options, Output};
use std::process::ExitCode;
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
    let Some(Options {
        display,
        mut paths,
        include,
        stdin,
        root,
        mut rule_paths,
        project_rules,
        action,
        native,
        runtime_only,
        executable,
        program_args,
        perl_ops,
    }) = options::parse(std::env::args().skip(1))?
    else {
        return Ok(0);
    };
    let strict = display.strict;
    let mut ws = Workspace::default();
    if let Some(input) = perl_ops {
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
    let isolated = runtime_only || matches!(executable, Some(Output::Materialize | Output::Format));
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
            .any(|d| kataron::workspace::provider_imports(d).next().is_some())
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
        if execute == Output::Format {
            print!("{}", ws.docs[file].formatted());
            return Ok(0);
        }
        if execute == Output::Materialize && kataron::source::is_interface(file) {
            return Err("a .pt interface cannot be materialized".into());
        }
        if execute == Output::Materialize {
            print!("{}", kataron::materialize(&ws.docs[file])?);
            return Ok(0);
        }
        let src = if native {
            ws.emit_native_perl(file, strict, runtime_only)?
        } else {
            ws.emit_checked_perl(file, strict)?
        };
        if execute == Output::Emit {
            print!("{src}");
            return Ok(0);
        }
        return execute::run(file, &src, &include, &program_args);
    }
    report::write(&ws, display)
}

//! Decode and validate command-line arguments before loading the workspace.
use super::proof::Action;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Output {
    Run,
    Emit,
    Materialize,
    Format,
}

pub(super) struct Display {
    pub strict: bool,
    pub json: bool,
    pub verbose: bool,
    pub types: bool,
    pub explain: bool,
    pub runtime: bool,
}

pub(super) struct Options {
    pub display: Display,
    pub paths: Vec<PathBuf>,
    pub include: Vec<String>,
    pub stdin: bool,
    pub root: Option<PathBuf>,
    pub rule_paths: Vec<PathBuf>,
    pub project_rules: bool,
    pub action: Option<Action>,
    pub native: bool,
    pub runtime_only: bool,
    pub executable: Option<Output>,
    pub program_args: Vec<String>,
    pub perl_ops: Option<String>,
}

pub(super) fn parse(mut argv: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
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
                return Ok(None);
            }
            "--version" => {
                println!("kataron-check {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            "--" if executable == Some(Output::Run)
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
            "--emit-perl" if executable.is_none() => executable = Some(Output::Emit),
            "--run" if executable.is_none() => executable = Some(Output::Run),
            "--materialize" if executable.is_none() => executable = Some(Output::Materialize),
            "--format" if executable.is_none() => executable = Some(Output::Format),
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

    if (native || runtime_only) && !matches!(executable, Some(Output::Run | Output::Emit))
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
    if perl_ops.is_some() && (action.is_some() || paths.is_empty()) {
        return Err("--perl-ops requires source files in check mode".into());
    }
    Ok(Some(Options {
        display: Display {
            strict,
            json,
            verbose,
            types,
            explain,
            runtime,
        },
        paths,
        include,
        stdin,
        root,
        rule_paths,
        project_rules,
        action,
        native,
        runtime_only,
        executable,
        program_args,
        perl_ops,
    }))
}

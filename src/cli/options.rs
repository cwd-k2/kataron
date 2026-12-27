//! Parse arguments before opening a workspace. Keep the project root, proof
//! file and run arguments separate from the source paths.
use super::command::{Command::*, Spec};
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct Display {
    pub json: bool,
    pub baseline_moves: bool,
    pub verbose: bool,
    pub types: bool,
    pub explain: bool,
}

#[derive(Default)]
pub(super) struct Options {
    pub display: Display,
    pub strict: bool,
    pub selection: super::policy::Selection,
    pub baseline: Option<PathBuf>,
    pub paths: Vec<PathBuf>,
    pub include: Vec<String>,
    pub stdin: bool,
    pub root: Option<PathBuf>,
    pub rule_paths: Vec<PathBuf>,
    pub no_project_rules: bool,
    pub proof: Option<PathBuf>,
    pub native: bool,
    pub runtime_only: bool,
    pub program_args: Vec<String>,
    pub perl_ops: Option<String>,
}

pub(super) fn parse(
    spec: &Spec,
    mut argv: impl Iterator<Item = String>,
) -> Result<Option<Options>, String> {
    let command = spec.command;
    let mut opts = Options::default();
    let mut positional = false;
    while let Some(arg) = argv.next() {
        if !positional && matches!(arg.as_str(), "--help" | "-h") {
            spec.help();
            return Ok(None);
        }
        #[cfg(feature = "lsp")]
        if command == Lsp {
            return Err(format!("lsp does not accept '{arg}'"));
        }
        if !positional && arg == "--" {
            if command == Run && (opts.stdin || !opts.paths.is_empty()) {
                opts.program_args.extend(argv);
                break;
            }
            positional = true;
            continue;
        }
        if arg == "-" {
            if opts.stdin || matches!(command, Prove | Verify | RuntimeProofs | VendorInterfaces) {
                return Err(format!("invalid stdin input for {}", spec.name));
            }
            opts.stdin = true;
            continue;
        }
        if positional || !arg.starts_with('-') {
            if command == Verify && opts.proof.is_none() {
                opts.proof = Some(arg.into());
            } else {
                opts.paths.push(arg.into());
            }
            continue;
        }
        let flag = if arg.starts_with("-I") { "-I" } else { &arg };
        if !command.accepts(flag) {
            return Err(format!(
                "unknown option '{arg}' for {}. See 'kataron {} --help'",
                spec.name, spec.name
            ));
        }
        let mut value = || {
            argv.next()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("{arg} needs a value"))
        };
        match flag {
            "--strict" => opts.strict = true,
            "--strict-path" => opts.selection.paths.push(value()?.into()),
            "--strict-sub" => {
                opts.selection.subs.insert(value()?);
            }
            "--baseline-moves" => opts.display.baseline_moves = true,
            "--baseline" => {
                if opts.baseline.replace(value()?.into()).is_some() {
                    return Err("--baseline needs a single JSON report".into());
                }
            }
            "--types" => opts.display.types = true,
            "--json" => opts.display.json = true,
            "--explain" => opts.display.explain = true,
            "--verbose" => opts.display.verbose = true,
            "--native" => opts.native = true,
            "--runtime-only" => opts.runtime_only = true,
            "--no-project-rules" => opts.no_project_rules = true,
            "--rules" => opts.rule_paths.push(value()?.into()),
            "--perl-ops" => opts.perl_ops = Some(value()?),
            "-I" => opts.include.push(if arg.len() > 2 {
                arg[2..].to_owned()
            } else {
                value()?
            }),
            "--root" => {
                let dir = PathBuf::from(value()?);
                if !dir.is_dir() || opts.root.is_some() {
                    return Err("--root needs a single directory".into());
                }
                opts.root = Some(dir);
            }
            _ => unreachable!("validated command option"),
        }
    }
    if opts.strict && (!opts.selection.is_empty() || opts.baseline.is_some()) {
        return Err(
            "--strict cannot be combined with --strict-path, --strict-sub or --baseline".into(),
        );
    }
    if opts.display.baseline_moves
        && (opts.stdin || (!opts.display.json && opts.baseline.is_none()))
    {
        return Err("--baseline-moves requires filesystem inputs and --json or --baseline".into());
    }
    if opts.stdin && opts.baseline.is_some() {
        return Err("--baseline requires filesystem inputs".into());
    }
    if opts.runtime_only && (!opts.native || opts.strict) {
        return Err("--runtime-only requires --native without --strict".into());
    }
    if matches!(command, Run | Emit | Materialize | Fmt)
        && (opts.paths.len() + usize::from(opts.stdin) != 1
            || opts.paths.iter().any(|p| !p.is_file()))
    {
        return Err(format!("{} requires a single source file or -", spec.name));
    }
    if (command == RuntimeProofs || opts.perl_ops.is_some())
        && opts.paths.is_empty()
        && opts.root.is_none()
    {
        return Err("expected source paths or --root".into());
    }
    if opts.perl_ops.is_some() && (opts.stdin || opts.display.types || opts.display.explain) {
        return Err("--perl-ops cannot be combined with stdin, --types or --explain".into());
    }
    Ok(Some(opts))
}

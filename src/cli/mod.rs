mod command;
mod execute;
mod options;
mod proof;
mod report;

use command::Command::{self, *};
use kataron::{
    Workspace,
    rules::{MANIFEST, Rules},
    workspace::{PerlPath, default_root},
};
use options::Options;

pub(crate) fn run(mut argv: impl Iterator<Item = String>) -> Result<u8, String> {
    let Some(name) = argv.next() else {
        command::help();
        return Ok(2);
    };
    match name.as_str() {
        "--help" | "-h" => command::help(),
        "--version" | "-V" => println!("kataron {}", env!("CARGO_PKG_VERSION")),
        // Private byte-stream protocol used by flagged imports. Its arguments
        // are Perl metadata, including source names that can start with '-'.
        "perl-filter" => return filter(argv.collect()),
        name => {
            let spec = command::lookup(name)?;
            let Some(opts) = options::parse(spec, argv)? else {
                return Ok(0);
            };
            return match spec.command {
                #[cfg(feature = "lsp")]
                Lsp => crate::lsp::serve()
                    .map(|()| 0)
                    .map_err(|e| format!("lsp: {e}")),
                Fmt | Materialize => transform(spec.command, &opts),
                Check | RuntimeProofs | Prove | Verify | Emit | Run => analyze(spec.command, opts),
            };
        }
    }
    Ok(0)
}

fn filter(args: Vec<String>) -> Result<u8, String> {
    let src = std::io::read_to_string(std::io::stdin()).map_err(|e| e.to_string())?;
    let mut ws = Workspace::default();
    let manifest = std::path::Path::new(MANIFEST);
    if manifest.is_file() {
        ws.set_rules(Rules::load(manifest)?);
    }
    print!("{}", ws.emit_filter(&args, &src)?);
    Ok(0)
}

// Syntax-only commands work even if project rules or imported files are broken.
fn transform(command: Command, opts: &Options) -> Result<u8, String> {
    let doc = if let Some(path) = opts.paths.first() {
        if command == Materialize && kataron::source::is_interface(path) {
            return Err("a .pt interface cannot be materialized".into());
        }
        kataron::Document::read(path).map_err(|e| format!("{}: {e}", path.display()))?
    } else {
        kataron::Document::new(
            std::io::read_to_string(std::io::stdin()).map_err(|e| e.to_string())?,
        )
    };
    if doc.recoded() {
        return Err("source output requires UTF-8, including documentation".into());
    }
    if command == Fmt {
        print!("{}", doc.formatted());
    } else {
        print!("{}", kataron::materialize(&doc)?);
    }
    Ok(0)
}

fn analyze(command: Command, opts: Options) -> Result<u8, String> {
    let Options {
        display,
        mut paths,
        include,
        stdin,
        root,
        mut rule_paths,
        no_project_rules,
        proof,
        native,
        runtime_only,
        program_args,
        perl_ops,
    } = opts;
    let action = match command {
        Prove => Some(proof::Action::Prove),
        Verify => Some(proof::Action::Verify(
            proof.ok_or("verify requires a proof file")?,
        )),
        _ => None,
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
    let base = if let Some(root) = root {
        paths.insert(0, root.clone());
        root
    } else {
        default_root()
    };
    let manifest = base.join(MANIFEST);
    if !no_project_rules && manifest.try_exists().map_err(|e| e.to_string())? {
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

    for p in paths {
        if runtime_only && p.is_file() {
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
    if !runtime_only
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
    if matches!(command, Run | Emit) {
        let file = &entry;
        if !ws.docs.contains_key(file) {
            return Err("entry point missing".into());
        }
        if ws.docs[file].recoded() {
            return Err("Perl output requires a UTF-8 source file, including documentation".into());
        }
        let src = if native {
            ws.emit_native_perl(file, strict, runtime_only)?
        } else {
            ws.emit_checked_perl(file, strict)?
        };
        if command == Emit {
            print!("{src}");
            return Ok(0);
        }
        return execute::run(file, &src, &include, &program_args);
    }
    report::write(&ws, display, command == RuntimeProofs)
}

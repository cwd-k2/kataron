mod baseline;
mod command;
mod execute;
mod filter;
mod inputs;
mod options;
mod policy;
mod proof;
mod report;

use command::Command::{self, *};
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
        "perl-filter" => return filter::run(argv.collect()),
        name => {
            let spec = command::lookup(name)?;
            let Some(opts) = options::parse(spec, argv)? else {
                return Ok(0);
            };
            return match spec.command {
                #[cfg(feature = "lsp")]
                Lsp => kataron_lsp::serve()
                    .map(|()| 0)
                    .map_err(|e| format!("lsp: {e}")),
                VendorInterfaces => {
                    let [catalog] = opts.paths.as_slice() else {
                        return Err("vendor-interfaces requires one catalog directory".into());
                    };
                    let root = opts.root.as_deref().unwrap_or(std::path::Path::new("."));
                    let count = kataron_project::vendor_interfaces(root, catalog)
                        .map_err(|e| e.to_string())?;
                    println!("{count} interface files verified");
                    Ok(0)
                }
                Fmt | Materialize => transform(spec.command, &opts),
                Check | RuntimeProofs | Prove | Verify | Emit | Run => analyze(spec.command, opts),
            };
        }
    }
    Ok(0)
}

// Syntax-only commands work even if project rules or imported files are broken.
fn transform(command: Command, opts: &Options) -> Result<u8, String> {
    let doc = if let Some(path) = opts.paths.first() {
        if command == Materialize && kataron::source::is_interface(path) {
            return Err("a .pt interface cannot be materialized".into());
        }
        kataron_project::read_document(path).map_err(|e| format!("{}: {e}", path.display()))?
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
        print!("{}", kataron_emit::materialize(&doc, execute::generator)?);
    }
    Ok(0)
}

fn analyze(command: Command, mut opts: Options) -> Result<u8, String> {
    let action = match command {
        Prove => Some(proof::Action::Prove),
        Verify => Some(proof::Action::Verify(
            opts.proof.take().ok_or("verify requires a proof file")?,
        )),
        _ => None,
    };
    let inputs = inputs::Inputs::prepare(&opts)?;
    // Theory replay must bypass source loading and rule saturation.
    if let Some(request) = action.as_ref().filter(|_| !inputs.has_sources()) {
        return request.project(&inputs.manifests());
    }
    let base = inputs.base;
    let entry = inputs.entry();
    let ws = inputs.load()?;
    if let Some(request) = action {
        return request.sources(&ws, opts.strict);
    }
    if matches!(command, Run | Emit) {
        let file = &entry;
        let doc = ws.docs.get(file).ok_or("entry point missing")?;
        if doc.recoded() {
            return Err("Perl output requires a UTF-8 source file, including documentation".into());
        }
        let src = if opts.native {
            kataron_emit::emit_native_perl(&ws, file, opts.strict, opts.runtime_only)?
        } else {
            kataron_emit::emit_checked_perl(&ws, file, opts.strict)?
        };
        if command == Emit {
            print!("{src}");
            return Ok(0);
        }
        return execute::run(file, &src, &opts.include, &opts.program_args);
    }
    let root = base.canonicalize().map_err(|e| e.to_string())?;
    let Options {
        display,
        baseline,
        strict,
        selection,
        ..
    } = opts;
    let baseline = baseline
        .map(|file| baseline::Baseline::load(&file, &root, display.baseline_moves))
        .transpose()?;
    let mut policy = policy::Policy::new(strict, baseline);
    let (reports, proofs) = if command == RuntimeProofs {
        let (reports, proofs) = kataron_emit::analyze_runtime(&ws);
        (reports, Some(proofs))
    } else {
        let (reports, resolved) = ws.analyze_with(|checked| policy.select(checked, selection));
        resolved?;
        (reports, None)
    };
    Ok(report::write(&ws, reports, display, proofs, policy, &root))
}

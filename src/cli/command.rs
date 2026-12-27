//! The public command list is also the source of command discovery and help.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Command {
    Check,
    Run,
    Emit,
    Fmt,
    Materialize,
    Prove,
    Verify,
    RuntimeProofs,
    VendorInterfaces,
    #[cfg(feature = "lsp")]
    Lsp,
}

use Command::*;

pub(super) struct Spec {
    pub command: Command,
    pub name: &'static str,
    usage: &'static str,
    description: &'static str,
}

const fn spec(
    command: Command,
    name: &'static str,
    usage: &'static str,
    description: &'static str,
) -> Spec {
    Spec {
        command,
        name,
        usage,
        description,
    }
}

const COMMANDS: &[Spec] = &[
    spec(
        Check,
        "check",
        "[FILE|DIR|- ...]",
        "Check sources and report diagnostics",
    ),
    spec(
        Run,
        "run",
        "FILE|- [-- ARGS...]",
        "Check and execute a trusted Perl program",
    ),
    spec(Emit, "emit", "FILE|-", "Print checked Perl source"),
    spec(
        Fmt,
        "fmt",
        "FILE|-",
        "Print source with formatted annotations",
    ),
    spec(
        Materialize,
        "materialize",
        "FILE|-",
        "Evaluate trusted declaration generators and print source",
    ),
    spec(
        Prove,
        "prove",
        "[FILE|DIR ...]",
        "Generate source certificates or project proofs",
    ),
    spec(
        Verify,
        "verify",
        "PROOF.json [FILE|DIR ...]",
        "Replay source certificates or project proofs",
    ),
    spec(
        RuntimeProofs,
        "runtime-proofs",
        "FILE|DIR ...",
        "Export native runtime evidence as JSON",
    ),
    spec(
        VendorInterfaces,
        "vendor-interfaces",
        "CATALOG",
        "Install locked declarations from a local catalog",
    ),
    #[cfg(feature = "lsp")]
    spec(Lsp, "lsp", "", "Start the language server over stdio"),
];

pub(super) fn lookup(name: &str) -> Result<&'static Spec, String> {
    COMMANDS
        .iter()
        .find(|s| s.name == name)
        .ok_or_else(|| format!("unknown command '{name}'. See 'kataron --help'"))
}

pub(super) fn help() {
    println!("Usage: kataron <COMMAND> [OPTIONS]\n\nCommands:");
    for spec in COMMANDS {
        println!("  {:<16} {}", spec.name, spec.description);
    }
    println!(
        "\nUse 'kataron <COMMAND> --help' for command options or 'kataron --version' for the version."
    );
}

impl Spec {
    pub fn help(&self) {
        println!("{}\n", self.description);
        #[cfg(feature = "lsp")]
        if self.command == Lsp {
            println!("Usage: kataron lsp");
            return;
        }
        if matches!(self.command, Fmt | Materialize) {
            println!("Usage: kataron {} {}", self.name, self.usage);
            return;
        }
        println!(
            "Usage: kataron {} [OPTIONS] {}\n\nOptions:",
            self.name, self.usage
        );
        for (name, description) in OPTIONS {
            if self
                .command
                .accepts(name.split_whitespace().next().unwrap())
            {
                println!("  {name:<22} {description}");
            }
        }
        println!("  -h, --help             Show this help");
    }
}

const OPTIONS: &[(&str, &str)] = &[
    ("--strict", "Fail on Unchecked as well as errors"),
    (
        "--strict-path PATH",
        "Require strict checks in a loaded file or directory (repeatable)",
    ),
    (
        "--strict-sub NAME",
        "Require strict checks in a qualified subroutine (repeatable)",
    ),
    (
        "--baseline FILE",
        "Fail on new findings compared with a previous JSON report",
    ),
    (
        "--baseline-moves",
        "Track unchanged statements in JSON baselines across line shifts",
    ),
    ("--types", "List declaration types"),
    ("--explain", "Include evidence and diagnostic origins"),
    ("--json", "Write a JSON report"),
    ("--verbose", "Show compiled functions and summary on stderr"),
    ("--native", "Target the Magic v2 runtime"),
    (
        "--runtime-only",
        "Use native runtime checks without --strict (requires --native)",
    ),
    ("--perl-ops FILE", "Read compiled Perl operations from JSON"),
    ("-I DIR", "Add an interface search directory (repeatable)"),
    ("--root DIR", "Load a project root"),
    ("--rules FILE", "Load a rule manifest (repeatable)"),
    (
        "--no-project-rules",
        "Skip automatic rule manifest discovery",
    ),
];

impl Command {
    pub fn accepts(self, option: &str) -> bool {
        match option {
            "--strict" => matches!(self, Check | Prove | Verify | Run | Emit | RuntimeProofs),
            "--strict-path" | "--strict-sub" | "--baseline" | "--baseline-moves" => self == Check,
            "--types" | "--json" | "--explain" => self == Check,
            "--verbose" | "--perl-ops" => matches!(self, Check | RuntimeProofs),
            "--native" | "--runtime-only" => matches!(self, Run | Emit),
            "--root" if self == VendorInterfaces => true,
            "-I" | "--root" | "--rules" | "--no-project-rules" => {
                matches!(self, Check | Prove | Verify | Run | Emit | RuntimeProofs)
            }
            _ => false,
        }
    }
}

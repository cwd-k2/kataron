//! Exercise the installed command shape in both feature configurations.
use std::process::{Command, Output};

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kataron"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn every_public_command_has_scoped_help() {
    let output = cli(&["--help"]);
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();
    let mut commands = vec![
        "check",
        "run",
        "emit",
        "fmt",
        "materialize",
        "prove",
        "verify",
        "runtime-proofs",
        "vendor-interfaces",
    ];
    if cfg!(feature = "lsp") {
        commands.push("lsp");
    } else {
        assert!(!help.contains("lsp"));
        assert_eq!(cli(&["lsp"]).status.code(), Some(2));
    }
    for name in commands {
        assert!(
            help.lines()
                .any(|line| line.split_whitespace().next() == Some(name))
        );
        let output = cli(&[name, "--help"]);
        assert!(
            output.status.success() && output.stderr.is_empty(),
            "{output:?}"
        );
        let usage = String::from_utf8(output.stdout).unwrap();
        assert!(usage.contains(&format!("Usage: kataron {name}")));
        for flag in ["--types", "--strict-path", "--strict-sub", "--baseline"] {
            assert_eq!(usage.contains(flag), name == "check");
        }
        assert_eq!(usage.contains("--native"), matches!(name, "run" | "emit"));
    }
}

#[test]
fn invalid_commands_and_options_fail_before_loading_sources() {
    for args in [
        &["example/generics.pl"][..],
        &["--strict", "example/generics.pl"],
        &["check", "--native", "-"],
        &["run", "--types", "-"],
        &["run", "--strict-sub", "main::x", "-"],
        &["runtime-proofs", "--baseline", "old.json", "."],
        &["check", "--baseline", "old.json", "-"],
        &["check", "--strict", "--baseline", "old.json"],
        &["emit", "--runtime-only", "-"],
        &["fmt", "--json", "-"],
        &["verify"],
        &["runtime-proofs"],
        &["lsp", "extra"],
    ] {
        let out = cli(args);
        assert_eq!(out.status.code(), Some(2), "{args:?} {out:?}");
        assert!(out.stdout.is_empty() && !out.stderr.is_empty());
    }
}

#[test]
fn formatting_is_independent_of_project_rules_and_never_writes_source() {
    let dir = std::env::temp_dir().join(format!("kataron-format-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("kataron.rules.json"), "{").unwrap();
    let source = "my $value:Int=42;\n";
    let path = dir.join("-sample.pl");
    std::fs::write(&path, source).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kataron"))
        .current_dir(&dir)
        .args(["fmt", "--", "-sample.pl"])
        .output()
        .unwrap();
    let unchanged = std::fs::read_to_string(path).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .contains("$value: Int")
    );
    assert_eq!(unchanged, source);
}

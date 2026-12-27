use super::analyze;
use kataron::Workspace;
use std::{
    io::Write,
    process::{Command, Stdio},
};

#[test]
fn scripts_pass_strict_and_plain_scripts_run_without_xs() {
    let checked = Command::new(env!("CARGO_BIN_EXE_kataron"))
        .arg("check")
        .args([
            "--strict",
            "--types",
            "--json",
            "--no-project-rules",
            "tests/fixtures/daily",
            "example/daily",
        ])
        .output()
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&checked.stdout).unwrap();
    assert!(checked.status.success(), "{json}");
    assert_eq!(json["unchecked"], 0);
    assert_eq!(json["files"], 19);
    assert!(
        json["types"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| !s["type"].as_str().unwrap().contains("Unchecked")),
        "{json}"
    );
    for (name, args, input, expected) in [
        ("lines", vec!["tests/fixtures/daily/in.tsv"], "", "2\n"),
        ("sum", vec![], "a\t2\nb\tbogus\nbad\nc\t3\n", "5\n"),
        ("count", vec![], "", "blue 1\nred 2\n"),
        ("squares", vec![], "", "4,16\n"),
        ("date", vec!["2025-08-14"], "", "2026-08-14\n"),
        ("port", vec![], "", "8081\n"),
        ("port", vec!["1234"], "", "1235\n"),
        ("options", vec![], "", "11\n"),
        ("options", vec!["--limit", "21"], "", "22\n"),
        ("config", vec![], "", "5\n"),
        ("path", vec![], "", "data/log.txt\n"),
    ] {
        let mut child = Command::new("perl")
            .arg(format!("tests/fixtures/daily/{name}.pl"))
            .args(args)
            .env("KATARON_BIN", "must-not-run")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let result = child.wait_with_output().unwrap();
        assert!(
            result.status.success() && result.stderr.is_empty(),
            "{name}: {result:?}"
        );
        assert_eq!(
            String::from_utf8(result.stdout).unwrap().replace('\\', "/"),
            expected,
            "{name}"
        );
    }
}

#[test]
fn optional_inputs_need_validation_before_use() {
    let r = analyze(
        r#"
use File::Spec;
my ($pid,$tid)=<STDIN>;
my $match=$pid == $$;
my $path=File::Spec->catfile("dir",shift);
my $line='x';
if ($line =~ /^(\d+)?x$/){my $optional: Str=$1;}
"#,
    );
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["TypeMismatch"; 3],
        "{:?}",
        r.issues()
    );
}

#[test]
fn the_typed_examples_reject_bad_inputs() {
    let cases = [
        (
            include_str!("../../../example/daily/count.pl"),
            "$freq{$word}++;",
            "$freq{$word}='wrong';",
        ),
        (
            include_str!("../../../example/daily/squares.pl"),
            "square($_)",
            "square('bad')",
        ),
        (
            include_str!("../../../example/daily/options.pl"),
            "limit=i",
            "limit=s",
        ),
        (
            include_str!("../../../example/daily/config.pl"),
            "[2,3]",
            r#"[2,"bad"]"#,
        ),
        (
            include_str!("../../../example/daily/lines.pl"),
            "count_lines($path);",
            "count_lines(1);",
        ),
        (
            include_str!("../../../example/daily/path.pl"),
            "log_path('data')",
            "log_path(42)",
        ),
        (
            include_str!("../../../example/daily/sum.pl"),
            "int($value)",
            "'bad'",
        ),
        (
            include_str!("../../../example/daily/date.pl"),
            "return undef",
            "return 0",
        ),
        (
            include_str!("../../../example/daily/port.pl"),
            "int($arg)",
            "'bad'",
        ),
    ];
    for (src, old, new) in cases {
        assert_eq!(src.matches(old).count(), 1);
        let r = analyze(&src.replace(old, new));
        assert!(
            r.issues().iter().any(|d| d.code == "TypeMismatch"),
            "{new}: {:?}",
            r.issues()
        );
    }
}

#[test]
fn checkout_modules_pass_strict_and_preserve_the_boundary() {
    let status = Command::new(env!("CARGO_BIN_EXE_kataron"))
        .arg("check")
        .args(["--strict", "--no-project-rules", "example/checkout"])
        .status()
        .unwrap();
    assert!(status.success());
    let mut w = Workspace::default();
    w.insert(
        "Pricing.pm",
        include_str!("../../../example/checkout/lib/Pricing.pm").to_string(),
    );
    w.insert(
        "quote.pl",
        include_str!("../../../example/checkout/quote.pl")
            .replace("quote($item, $qty)", "quote($item, $sku)"),
    );
    let r = w.analyze();
    assert!(
        r["quote.pl"]
            .issues()
            .iter()
            .any(|d| d.code == "TypeMismatch" && d.message.contains("expected Int, got Str"))
    );
}

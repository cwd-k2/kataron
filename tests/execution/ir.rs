#[path = "../common/command.rs"]
mod command;
#[path = "../common/programs.rs"]
mod programs;
use kataron::Workspace;
use serde_json::{Value, json};
use std::{fs, process::Command};

const SOURCE: &str = r#"use v5.40;
use Kataron;
# Non-ASCII source prefix 変数
sub scale($n: Int): Num {
    my $x: Num = $n;
    my $factor = 3;
    $x = $x * $factor;
    return $x
}
sub choose($x: Int | Undef): Int {
    if (defined $x) { return $x } else { return 0 }
}
sub guard($x: Int | Undef): Int { return 0 unless defined $x; $x }
sub pick($x: Int | Undef): Int { defined $x ? $x : 0 }
sub store($n: Int): Int { my $x: Int = 0; if ($n) { $x = $n } $x }
sub identity<a: Type>($x: a): a { $x }
sub reuse($n: Int): Int { identity($n) }
sub label($flag: Bool): Str { $flag ? 'yes' : 'no' }
sub nullable($flag: Bool): Int | Undef { $flag ? 1 : undef }
sub alias_ref($n: Int): Int { my $x: Int = $n; my $r = \$x; $x }
sub arr($x: Int): ArrayRef<Int> { [$x,42] }
sub rec($x: Int): +{ id: Int } { +{id=>$x} }
sub upper($x: Str): Str { uc($x) }
sub folded($x: Int): Int { $x + (2 * 3) }
CHECK { print Kataron::Runtime::Optree::export_json(+{ (__FILE__) => 1 }) }
"#;

#[test]
fn live_perl_and_tree_sitter_agree_on_sites_flow_calls_and_proofs() {
    let file = std::env::temp_dir().join(format!("kataron-ir-{}.pl", std::process::id()));
    fs::write(&file, SOURCE).unwrap();
    let path = file.canonicalize().unwrap().to_string_lossy().into_owned();
    let mut ws = Workspace::default();
    ws.insert(&path, SOURCE.into());
    let emitted = kataron_emit::emit_native_perl(&ws, &path, false, false).unwrap();
    fs::write(&file, emitted).unwrap();
    let out = Command::new("perl")
        .args([
            concat!("-Mblib=", env!("CARGO_MANIFEST_DIR"), "/perl"),
            "-c",
            &path,
        ])
        .output()
        .unwrap();
    fs::remove_file(file).unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let (before, proofs) = kataron_emit::analyze_runtime(&ws);
    ws.load_perl_ops(&out.stdout).unwrap();
    let (after, linked) = kataron_emit::analyze_runtime(&ws);
    let report = &after[&path];
    assert_eq!(
        report.compiled(),
        [
            "main::scale",
            "main::choose",
            "main::guard",
            "main::pick",
            "main::store",
            "main::identity",
            "main::reuse",
            "main::label",
            "main::nullable",
            "main::arr",
            "main::rec",
            "main::upper"
        ]
    );
    assert_eq!(report.issues(), before[&path].issues());
    assert_eq!(report.symbols(), before[&path].symbols());
    assert_eq!(report.expressions(), before[&path].expressions());
    assert_eq!(report.evidence(), before[&path].evidence());
    assert!(proofs.iter().any(|f| f.function == "main::scale"));
    assert_eq!(json!(proofs), json!(linked));
}

fn input(ops: Value) -> Vec<u8> {
    serde_json::to_vec(
        &json!({"version":1,"functions":[{"file":"main.pl","function":"main::bad","ops":ops}]}),
    )
    .unwrap()
}

#[test]
fn errors_keep_source_spans_and_unmatched_ops_never_suppress_checks() {
    let mut ws = Workspace::default();
    ws.insert(
        "main.pl",
        "sub bad($n: Str): Int { my $copy: Int = $n; $copy }".into(),
    );
    let expected = ws.analyze();
    assert!(
        expected["main.pl"]
            .issues()
            .iter()
            .any(|d| d.code == "TypeMismatch")
    );
    let ops = json!([
        ["param", 0, "$n", 3],
        ["my", 0, "$copy", 7, "KataronSlot(Int)"],
        ["padsv", 0, "$n", 3],
        ["assign", 2],
        ["padsv", 0, "$copy", 7],
        ["block", 2]
    ]);
    ws.load_perl_ops(&input(ops.clone())).unwrap();
    let actual = ws.analyze();
    assert_eq!(actual["main.pl"].compiled(), ["main::bad"]);
    assert_eq!(actual["main.pl"].issues(), expected["main.pl"].issues());
    for (row, col, value) in [
        (4, 3, json!(3)),
        (1, 4, json!("KataronSlot(Str)")),
        (3, 0, json!("custom")),
        (5, 1, json!(4)),
        (0, 2, json!("$wrong")),
    ] {
        let mut stale = ops.clone();
        stale[row][col] = value;
        ws.load_perl_ops(&input(stale)).unwrap();
        let (reports, proofs) = kataron_emit::analyze_runtime(&ws);
        assert!(reports["main.pl"].compiled().is_empty());
        assert_eq!(reports["main.pl"].issues(), expected["main.pl"].issues());
        assert!(proofs.is_empty());
    }
    assert!(
        ws.load_perl_ops(br#"{"version":2,"functions":[]}"#)
            .is_err()
    );
}

#[test]
fn native_lessons_use_the_same_inputs_as_the_standalone_runner() {
    for &(name, expected) in programs::LESSONS {
        let path = fs::canonicalize(format!("example/{name}.pl")).unwrap();
        let mut ws = Workspace::default();
        let input = programs::lesson_root(name)
            .map(std::path::Path::new)
            .unwrap_or(&path);
        kataron_project::load(&mut ws, input).unwrap();
        let perl =
            kataron_emit::emit_native_perl(&ws, path.to_str().unwrap(), true, false).unwrap();
        assert_eq!(run_perl(&perl), expected, "{name}");
    }
}

#[test]
fn native_uses_the_same_reference_and_shipped_programs() {
    let mut w = Workspace::default();
    kataron_project::load(&mut w, std::path::Path::new("example")).unwrap();
    w.set_rules(
        kataron::rules::Rules::parse([
            include_bytes!("../../tests/fixtures/rules/example.json").as_slice()
        ])
        .unwrap(),
    );
    for &(name, expected) in programs::PROGRAMS {
        let path = fs::canonicalize(format!("example/{name}.pl")).unwrap();
        let perl = kataron_emit::emit_native_perl(&w, path.to_str().unwrap(), true, false).unwrap();
        assert_eq!(run_perl(&perl), expected, "{name}");
    }
    for (i, mut program) in programs::reference().into_iter().enumerate() {
        let mut w = Workspace::default();
        if i == 14 {
            program = command::ok("materialize", &program);
            program += "\nmy $x: RequestId=42; say $x;";
        }
        w.insert("ref.pl", program);
        let native = kataron_emit::emit_native_perl(&w, "ref.pl", false, false).unwrap();
        let portable = kataron_emit::emit_checked_perl(&w, "ref.pl", false).unwrap();
        assert_eq!(
            run_perl(&native),
            run_perl(&portable),
            "syntax.md block {i}"
        );
    }
}
#[test]
fn perl_reads_the_same_examples_and_reference_without_the_compiler() {
    for &(name, expected) in programs::PROGRAMS {
        let out = Command::new("perl")
            .args([
                concat!("-Mblib=", env!("CARGO_MANIFEST_DIR"), "/perl"),
                "-Iexample/extension",
            ])
            .arg(format!("example/{name}.pl"))
            .env("KATARON_BIN", "missing-checker")
            .output()
            .unwrap();
        assert!(
            out.status.success() && out.stderr.is_empty(),
            "{name}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(String::from_utf8(out.stdout).unwrap(), expected, "{name}");
    }
    for (i, program) in programs::reference().into_iter().enumerate() {
        let output = run_perl(&format!("use Kataron;\n{program}"));
        if i == 6 {
            assert_eq!(output, "n=42\n")
        }
    }
}
fn run_perl(src: &str) -> String {
    run_with(&mut Command::new("perl"), src, "perl")
}

fn run_with(cmd: &mut Command, src: &str, label: &str) -> String {
    use std::{io::Write, process::Stdio};
    let mut child = cmd
        .args([concat!("-Mblib=", env!("CARGO_MANIFEST_DIR"), "/perl"), "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(src.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{label}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn checked_imports_preserve_example_output() {
    for &(name, expected) in programs::PROGRAMS {
        let src = fs::read_to_string(format!("example/{name}.pl")).unwrap();
        for flags in ["':check'", "':runtime'", "qw(:check :runtime)"] {
            let program = src.replace("use Kataron;", &format!("use Kataron {flags};"));
            assert_ne!(program, src);
            let cmd = &mut Command::new("perl");
            if name.starts_with("extension/") {
                cmd.current_dir("example/extension").arg("-I.");
            }
            cmd.env("KATARON_BIN", env!("CARGO_BIN_EXE_kataron"));
            let label = format!("{name} {flags}");
            assert_eq!(run_with(cmd, &program, &label), expected, "{label}");
        }
    }
}

#[test]
fn caught_record_writes_agree_across_direct_portable_and_native_execution() {
    let program = r#"
use v5.40;
use Kataron;
def Cell: Type = +{ value: Str | Undef };
sub attempt[State]($r: Cell, $stop: Int): Str {
    my $a = $r;
    eval {
        $a->{value} = undef;
        die 'stop' if $stop;
        $a->{value} = 'new';
    };
    return $r->{value} // 'empty';
}
my $r: Cell = +{ value => 'old' };
say attempt($r, 1);
say attempt($r, 0);
"#;
    let mut ws = Workspace::default();
    ws.insert("app.pl", program.into());
    let expected = "empty\nnew\n";
    assert_eq!(run_perl(program), expected);
    for code in [
        kataron_emit::emit_checked_perl(&ws, "app.pl", true).unwrap(),
        kataron_emit::emit_native_perl(&ws, "app.pl", true, false).unwrap(),
    ] {
        assert_eq!(run_perl(&code), expected);
    }
    ws.insert("app.pl", program.replace(" // 'empty'", ""));
    assert!(kataron_emit::emit_checked_perl(&ws, "app.pl", true).is_err());
    assert!(kataron_emit::emit_native_perl(&ws, "app.pl", true, false).is_err());
}

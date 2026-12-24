use kataron::Workspace;
use serde_json::{Value, json};
use std::{fs, process::Command};

const SOURCE: &str = r#"use v5.40;
use Kataron -check, -runtime;
# Non-ASCII source prefix 変数
sub scale :T(Int -> Num) ($n) {
    my $x :T(Num) = $n;
    my $factor = 3;
    $x = $x * $factor;
    return $x
}
sub choose :T(Int? -> Int) ($x) {
    if (defined $x) { return $x } else { return 0 }
}
sub guard :T(Int? -> Int) ($x) { return 0 unless defined $x; $x }
sub pick :T(Int? -> Int) ($x) { defined $x ? $x : 0 }
sub store :T(Int -> Int) ($n) { my $x :T(Int) = 0; if ($n) { $x = $n } $x }
sub identity :T(a -> a) ($x) { $x }
sub reuse :T(Int -> Int) ($n) { identity($n) }
sub label :T(Bool -> Str) ($flag) { $flag ? 'yes' : 'no' }
sub nullable :T(Bool -> Int?) ($flag) { $flag ? 1 : undef }
sub alias_ref :T(Int -> Int) ($n) { my $x :T(Int) = $n; my $r = \$x; $x }
sub arr :T(Int -> [Int]) ($x) { [$x,42] }
sub rec :T(Int -> {id:Int}) ($x) { +{id=>$x} }
sub upper :T(Str -> Str) ($x) { uc($x) }
sub folded :T(Int -> Int) ($x) { $x + (2 * 3) }
CHECK { print Kataron::Optree::export_json({ (__FILE__) => 1 }) }
"#;

#[test]
fn live_perl_and_tree_sitter_agree_on_sites_flow_calls_and_proofs() {
    for runtime in [true, false] {
        let file =
            std::env::temp_dir().join(format!("kataron-ir-{}-{runtime}.pl", std::process::id()));
        let source = if runtime {
            SOURCE.to_owned()
        } else {
            SOURCE.replace("-check, -runtime", "-check")
        };
        fs::write(&file, &source).unwrap();
        let path = file.canonicalize().unwrap().to_string_lossy().into_owned();
        let out = Command::new("perl")
            .args(["-Mblib", "-c", &path])
            .env("KATARON_CHECK_BIN", env!("CARGO_BIN_EXE_kataron-check"))
            .output()
            .unwrap();
        fs::remove_file(file).unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let mut ws = Workspace::default();
        ws.insert(&path, source);
        let (before, proofs) = ws.analyze_runtime();
        ws.load_perl_ops(&out.stdout).unwrap();
        let (after, linked) = ws.analyze_runtime();
        let report = &after[&path];
        assert_eq!(
            report.compiled,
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
        assert_eq!(report.issues, before[&path].issues);
        assert_eq!(report.symbols, before[&path].symbols);
        assert_eq!(report.expressions, before[&path].expressions);
        assert_eq!(report.evidence, before[&path].evidence);
        assert!(proofs.iter().any(|f| f.function == "main::scale"));
        assert_eq!(json!(proofs), json!(linked));
    }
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
        "sub bad :T(Str -> Int) ($n) { my $copy :T(Int) = $n; $copy }".into(),
    );
    let expected = ws.analyze();
    assert!(
        expected["main.pl"]
            .issues
            .iter()
            .any(|d| d.code == "TypeMismatch")
    );
    let ops = json!([
        ["param", 0, "$n", 3],
        ["my", 0, "$copy", 7, "T(Int)"],
        ["padsv", 0, "$n", 3],
        ["assign", 2],
        ["padsv", 0, "$copy", 7],
        ["block", 2]
    ]);
    ws.load_perl_ops(&input(ops.clone())).unwrap();
    let actual = ws.analyze();
    assert_eq!(actual["main.pl"].compiled, ["main::bad"]);
    assert_eq!(actual["main.pl"].issues, expected["main.pl"].issues);
    for (row, col, value) in [
        (4, 3, json!(3)),
        (1, 4, json!("T(Str)")),
        (3, 0, json!("custom")),
        (5, 1, json!(4)),
        (0, 2, json!("$wrong")),
    ] {
        let mut stale = ops.clone();
        stale[row][col] = value;
        ws.load_perl_ops(&input(stale)).unwrap();
        let (reports, proofs) = ws.analyze_runtime();
        assert!(reports["main.pl"].compiled.is_empty());
        assert_eq!(reports["main.pl"].issues, expected["main.pl"].issues);
        assert!(proofs.is_empty());
    }
    assert!(
        ws.load_perl_ops(br#"{"version":2,"functions":[]}"#)
            .is_err()
    );
}

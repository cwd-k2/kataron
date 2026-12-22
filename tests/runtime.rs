use kataron::Workspace;
use std::{fs, process::Command};

#[test]
fn export_only_closed_proofs_from_the_final_report() {
    let mut ws = Workspace::default();
    ws.insert(
        "proof.pl",
        r#"
        package Example;
        use Kataron -runtime;
        type Count = Int;
        sub threshold :T(Count -> Bool) ($n) { $n > 42 }
        sub flipped :T(Int, Int -> Bool) ($x,$y) { return $y < $x }
        sub widen :T(Int -> Num) ($n) { $n }
        sub user :T(Any -> Bool) ($n) { !$n }
        sub overflow :T(Int -> Int) ($n) { $n + 1 }
        sub call :T(Int -> Bool) ($n) { threshold($n) }
        sub mutable :T(Int -> Bool) ($n) { $n = 2; $n > 1 }
        sub unknown :T(Int -> Num) ($n) { external($n) }
    "#
        .into(),
    );
    let (reports, proofs) = ws.analyze_runtime();
    assert!(
        reports["proof.pl"]
            .issues
            .iter()
            .all(|i| i.code == "Unchecked")
    );
    let shapes: Vec<_> = proofs
        .iter()
        .map(|p| (p.function.as_str(), p.shape.as_str()))
        .collect();
    assert_eq!(
        shapes,
        [
            ("Example::threshold", "Bool Int : p0 i42 gt"),
            ("Example::flipped", "Bool Int Int : p1 p0 lt"),
            ("Example::widen", "Num Int : p0"),
        ]
    );
}

#[test]
fn checker_errors_release_no_partial_proofs() {
    let path = std::env::temp_dir().join(format!("kataron-returns-{}.pl", std::process::id()));
    fs::write(
        &path,
        "sub ok :T(Int -> Bool) ($n) { $n > 0 }\nsub bad :T(Int -> Int) ($n) { 'x' }",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kataron-check"))
        .arg("--runtime-proofs")
        .arg(&path)
        .output()
        .unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("TypeMismatch"));
}

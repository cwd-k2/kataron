use kataron::Workspace;
use std::{fs, process::Command};

#[test]
fn export_only_closed_proofs_from_the_final_report() {
    let mut ws = Workspace::default();
    ws.insert(
        "proof.pl",
        r#"
        package Example;
        use Kataron;
        def Count: Type = Int;
        sub threshold($n: Count): Bool { $n > 42 }
        sub flipped($x: Int, $y: Int): Bool { return $y < $x }
        sub widen($n: Int): Num { $n }
        sub user($n: Any): Bool { !$n }
        sub overflow($n: Int): Int { $n + 1 }
        sub call($n: Int): Bool { threshold($n) }
        sub mutable($n: Int): Bool { $n = 2; $n > 1 }
        sub unknown($n: Int): Num { external($n) }
    "#
        .into(),
    );
    let (reports, proofs) = kataron_emit::analyze_runtime(&ws);
    assert!(
        reports["proof.pl"]
            .issues()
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
        "sub ok($n: Int): Bool { $n > 0 }\nsub bad($n: Int): Int { 'x' }",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kataron"))
        .arg("runtime-proofs")
        .arg(&path)
        .output()
        .unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("TypeMismatch"));
}

#[test]
fn pad_witness_keeps_statement_order_source_offsets_and_storage_bounds() {
    let text = r#"use Kataron;
# 変数
sub scale($n: Int): Num {
    my $x: Num = $n;
    my $factor = 3;
    $x = $x * $factor;
    return $x
}
sub fixed(): Int { my $x: Int = 42; $x }
"#;
    let mut ws = Workspace::default();
    ws.insert("locals.pl", text.into());
    let (reports, proofs) = kataron_emit::analyze_runtime(&ws);
    assert!(reports["locals.pl"].issues().is_empty());
    assert_eq!(proofs.len(), 2);
    assert_eq!(
        proofs[0].shape,
        "Num Int : p0 my $x KataronSlot(Num) ; i3 my $factor - ; l0 l1 multiply set l0 ; l0"
    );
    let pads = &proofs[0].pads;
    assert_eq!(pads.len(), 2);
    assert_eq!(pads[0].start, text.find("$x").unwrap());
    assert_eq!(pads[0].declared.as_deref(), Some("Num"));
    assert_eq!(pads[0].inferred, "Int");
    assert_eq!(pads[1].start, text.find("$factor").unwrap());
    assert_eq!(pads[1].declared, None);
    assert_eq!(proofs[1].shape, "Int : i42 my $x KataronSlot(Int) ; l0");
}

#[test]
fn no_partial_pad_proof_for_escapes_shadowing_or_promotion() {
    let mut ws = Workspace::default();
    ws.insert(
        "fallback.pl",
        r#"
sub escape($n: Int): Int { my $x: Int = $n; my $ref = \$x; $x }
sub shadow($n: Int): Int { my $x: Int = $n; my $x: Int = 2; $x }
sub promote($n: Int): Int { my $x: Int = $n + 1; $x }
sub narrow($n: Int): Int { my $x: Num = $n + 1; my $y: Int = $x; $y }
sub mutate($n: Int): Int { my $x: Int = $n; $n = $x; $x }
sub condition($n: Int): Int { my $x: Int = $n; $x = 1 if $n; $x }
sub generic<a: Type>($n: a): a { my $x: a = $n; $x }
sub callback($n: Int): Int { my $x: Int = $n; external($x); $x }
"#
        .into(),
    );
    let (reports, proofs) = kataron_emit::analyze_runtime(&ws);
    assert!(
        reports["fallback.pl"]
            .issues()
            .iter()
            .all(|i| i.code == "Unchecked"),
        "{:?}",
        reports["fallback.pl"].issues()
    );
    assert!(proofs.is_empty(), "{proofs:?}");
}

#[test]
fn local_operands_belong_to_the_resolved_declaration_in_each_file() {
    let mut ws = Workspace::default();
    for (file, pkg, ty) in [("A.pm", "A", "Int"), ("B.pm", "B", "Str")] {
        ws.insert(
            file,
            format!("package {pkg}; sub f<ty: Type>($a: {ty}): {ty} {{ my $v: {ty} = $a; $v }}"),
        );
    }
    let (_, proofs) = kataron_emit::analyze_runtime(&ws);
    assert_eq!(proofs.len(), 2);
    assert_eq!(proofs[0].pads[0].start, proofs[1].pads[0].start);
    assert_eq!(proofs[0].pads[0].declared.as_deref(), Some("Int"));
    assert_eq!(proofs[1].pads[0].declared.as_deref(), Some("Str"));
}

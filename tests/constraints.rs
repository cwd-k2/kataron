use kataron::{Certificates, Workspace, rules::Rules};
use serde_json::json;
use std::{fs, process::Command};

fn workspace(s: &str) -> Workspace {
    let mut w = Workspace::default();
    w.set_rules(Rules::parse([include_bytes!("../kataron.rules.json").as_slice()]).unwrap());
    w.insert("app.pl", s.into());
    w
}
fn codes(s: &str) -> Vec<&'static str> {
    workspace(s).analyze()["app.pl"]
        .issues
        .iter()
        .map(|d| d.code)
        .collect()
}
#[test]
fn structural_propositions_use_the_assignment_relation() {
    let s = r#"use Kataron;
        prove Int <: Num;
        prove Int? <: (Str | Num)?;
        prove {x: Int, y: Str} <: {x: Int};
        prove (Num -> Int ![]) <: (Int -> Num ![IO]);
        prove [Int] <: [Num];
        prove (Int -> Num) <: (Num -> Int);
        prove (Int -> Num ![IO]) <: (Int -> Num ![]);
        prove (Int -> Num) <: (Int -> Num ![]);
        prove {} <: {x?: Int};"#;
    let r = workspace(s).analyze();
    assert_eq!(r["app.pl"].evidence.len(), 4, "{r:?}");
    assert_eq!(codes(s), ["Unproven"; 5]);
    assert_eq!(
        codes("my $a :T([Int])=[1]; my $b :T([Num])=$a;"),
        ["TypeMismatch"]
    );
}
#[test]
fn local_bounds_are_rigid_transitive_and_scoped() {
    let s = r#"sub inc :T(a -> Int where a <: Int) ($x){ $x+1 }
        sub pass :T(a, b -> Int where a <: b, b <: Int) ($x,$y){ inc($x) }
        pass(1,2); inc('bad');"#;
    assert_eq!(codes(s), ["Unproven"]);
    assert_eq!(
        codes("sub cyclic :T(a,b -> Num where a <: b, b <: a) ($x,$y){$x}"),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes("sub f :T(a -> a where a <: Num) ($x){1}"),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes("sub f :T(a -> a where a <: Num) ($x){$x} f($missing);"),
        ["Unproven"]
    );
}
#[test]
fn recursive_instances_cannot_leak_between_calls_or_functions() {
    let s = r#"sub show :T(a -> Str where Printable(a)) ($a){'ok'}
        sub yes :T(a -> Str where Printable(a)) ($a){ show([$a]) }
        sub no :T(a -> Str) ($a){ show($a) }
        show([[1]]); show([1.2]); show($missing);"#;
    let mut w = workspace(s);
    let mut snap = w.snapshot();
    let report = &snap.reports["app.pl"];
    let printable = |r: &kataron::Report| {
        r.evidence
            .iter()
            .filter(|p| p.goal.starts_with("Printable("))
            .count()
    };
    assert_eq!(printable(report), 2, "{report:?}");
    assert_eq!(codes(s), ["Unproven", "Unproven", "Unproven"]);
    w.insert("app.pl", s.replace("[1.2]", "[123]"));
    assert!(snap.update(&w, "app.pl"));
    assert_eq!(printable(&snap.reports["app.pl"]), 3);
    assert_eq!(snap.reports["app.pl"].issues.len(), 2);
}
#[test]
fn source_replay_recovers_inputs_and_checks_the_complete_obligation_set() {
    let s = include_str!("../example/extension/constraints.pl");
    let w = workspace(s);
    let r = w.analyze();
    assert!(r["app.pl"].issues.is_empty(), "{r:?}");
    let original: Certificates = r.into_iter().map(|(k, v)| (k, v.evidence)).collect();
    assert_eq!(original["app.pl"].len(), 8); // five claims and three inferred bodies
    let valid = |proof: &Certificates| {
        w.verify_sources(proof)
            .is_ok_and(|r| r["app.pl"].issues.is_empty())
    };
    assert!(valid(&original));
    assert!(!valid(&Certificates::new()));
    for i in 0..original["app.pl"].len() {
        let mut forged = original.clone();
        let p = &mut forged.get_mut("app.pl").unwrap()[i];
        p.steps.last_mut().unwrap().rule = Some("invented".into());
        assert!(!valid(&forged));
    }
    let mut missing = original.clone();
    missing.get_mut("app.pl").unwrap().pop();
    assert!(!valid(&missing));
    let mut circular = original.clone();
    circular.get_mut("app.pl").unwrap()[0]
        .steps
        .last_mut()
        .unwrap()
        .premises[0] = 99;
    assert!(!valid(&circular));
    let mut fabricated = original.clone();
    fabricated.get_mut("app.pl").unwrap()[3].steps[0].rule = None;
    assert!(!valid(&fabricated));
    // Preserve byte offsets while changing the available premise.
    let changed = workspace(&s.replace(
        "Str where Printable(a)) ($x) {\n    display",
        "Str where Different(a)) ($x) {\n    display",
    ));
    assert!(
        !changed.verify_sources(&original).unwrap()["app.pl"]
            .issues
            .is_empty()
    );
}
#[test]
fn project_and_source_queries_use_the_same_horn_proof() {
    let mut manifest: serde_json::Value =
        serde_json::from_str(include_str!("../kataron.rules.json")).unwrap();
    manifest["goals"] = json!([["Printable", ["array", ["array", "Int"]]]]);
    let rules = Rules::parse([manifest.to_string().as_bytes()]).unwrap();
    let proof = rules.proofs().unwrap();
    rules.verify(&proof).unwrap();
    let report = workspace("use Kataron; prove Printable([[Int]]);").analyze();
    assert_eq!(proof[0].steps, report["app.pl"].evidence[0].steps);
    manifest["goals"] = json!([["Printable", ["array", "Num"]]]);
    assert!(Rules::parse([manifest.to_string().as_bytes()]).is_err());
}
#[test]
fn source_cli_proofs_and_live_check_match_without_a_saved_manifest() {
    let exe = env!("CARGO_BIN_EXE_kataron-check");
    let src = "example/extension/constraints.pl";
    let out = Command::new(exe).args(["--prove", src]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let file = std::env::temp_dir().join(format!("kataron-source-{}.json", std::process::id()));
    fs::write(&file, out.stdout).unwrap();
    let run = || {
        Command::new(exe)
            .arg("--verify")
            .arg(&file)
            .arg(src)
            .output()
            .unwrap()
    };
    assert!(run().status.success());
    fs::write(&file, "{}").unwrap();
    assert!(!run().status.success());
    fs::remove_file(file).unwrap();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let run = Command::new("perl")
        .arg(concat!("-I", env!("CARGO_MANIFEST_DIR"), "/blib/arch"))
        .current_dir(std::env::temp_dir())
        .arg("-I")
        .arg(root.join("lib"))
        .arg("-I")
        .arg(root.join("example/extension"))
        .arg("-c")
        .arg(root.join(src))
        .env("KATARON_CHECK_BIN", exe)
        .output()
        .unwrap();
    assert!(run.status.success(), "{run:?}");
}

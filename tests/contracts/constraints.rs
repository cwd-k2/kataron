use kataron::{Certificates, Workspace, rules::Rules};
use serde_json::json;
use std::{fs, process::Command};

fn workspace(s: &str) -> Workspace {
    let mut w = Workspace::default();
    w.set_rules(
        Rules::parse([include_bytes!("../../example/extension/kataron.rules.json").as_slice()])
            .unwrap(),
    );
    w.insert("app.pl", s.into());
    w
}
fn codes(s: &str) -> Vec<&'static str> {
    workspace(s).analyze()["app.pl"]
        .issues()
        .iter()
        .map(|d| d.code)
        .collect()
}
#[test]
fn structural_propositions_use_the_assignment_relation() {
    let s = r#"use Kataron;
        def proof1: IsSubtype<Int, Num> = auto_prove();
        def proof2: IsSubtype<Int | Undef, Str | Num | Undef> = auto_prove();
        def proof3: IsSubtype<+{ x: Int, y: Str }, +{ x: Int }> = auto_prove();
        def proof4: IsSubtype<[Pure](Num) -> Int, [IO](Int) -> Num> = auto_prove();
        def proof5: IsSubtype<ArrayRef<Int>, ArrayRef<Num>> = auto_prove();
        def proof6: IsSubtype<(Int) -> Num, (Num) -> Int> = auto_prove();
        def proof7: IsSubtype<[IO](Int) -> Num, [Pure](Int) -> Num> = auto_prove();
        def proof8: IsSubtype<(Int) -> Num, [Pure](Int) -> Num> = auto_prove();
        def proof9: IsSubtype<+{}, +{ x?: Int }> = auto_prove();"#;
    let r = workspace(s).analyze();
    assert_eq!(r["app.pl"].evidence().len(), 4, "{r:?}");
    assert_eq!(codes(s), ["Unproven"; 5]);
    assert_eq!(
        codes("my $a: ArrayRef<Int>=[1]; my $b: ArrayRef<Num>=$a;"),
        ["TypeMismatch"]
    );
}
#[test]
fn local_bounds_are_rigid_transitive_and_scoped() {
    let s = r#"sub inc<a: Type>($x: a): Int where IsSubtype<a, Int>{ $x+1 }
        sub pass<a: Type, b: Type>($x: a, $y: b): Int where IsSubtype<a, b> & IsSubtype<b, Int>{ inc($x) }
        pass(1,2); inc('bad');"#;
    assert_eq!(codes(s), ["Unproven"]);
    assert_eq!(
        codes(
            "sub cyclic<a: Type, b: Type>($x: a, $y: b): Num where IsSubtype<a, b> & IsSubtype<b, a>{$x}"
        ),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes("sub f<a: Type>($x: a): a where IsSubtype<a, Num>{1}"),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes("sub f<a: Type>($x: a): a where IsSubtype<a, Num>{$x} f($missing);"),
        ["Unproven"]
    );
}
#[test]
fn recursive_instances_cannot_leak_between_calls_or_functions() {
    let s = r#"sub show<a: Type>($a: a): Str where Printable<a>{'ok'}
        sub yes<a: Type>($a: a): Str where Printable<a>{ show([$a]) }
        sub no<a: Type>($a: a): Str{ show($a) }
        show([[1]]); show([1.2]); show($missing);"#;
    let mut w = workspace(s);
    let mut snap = w.snapshot();
    let report = &snap.reports()["app.pl"];
    let printable = |r: &kataron::Report| {
        r.evidence()
            .iter()
            .filter(|p| p.goal.starts_with("Printable<"))
            .count()
    };
    assert_eq!(printable(report), 2, "{report:?}");
    assert_eq!(codes(s), ["Unproven", "Unproven", "Unproven"]);
    w.insert("app.pl", s.replace("[1.2]", "[123]"));
    assert!(snap.update(&w, "app.pl"));
    assert_eq!(printable(&snap.reports()["app.pl"]), 3);
    assert_eq!(snap.reports()["app.pl"].issues().len(), 2);
}
#[test]
fn source_replay_recovers_inputs_and_checks_the_complete_obligation_set() {
    let s = include_str!("../../example/extension/constraints.pl");
    let w = workspace(s);
    let r = w.analyze();
    assert!(r["app.pl"].issues().is_empty(), "{r:?}");
    let original: Certificates = r.into_iter().map(|(k, v)| (k, v.into_evidence())).collect();
    assert_eq!(original["app.pl"].len(), 8); // five claims and three inferred bodies
    let valid = |proof: &Certificates| {
        w.verify_sources(proof)
            .is_ok_and(|r| r["app.pl"].issues().is_empty())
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
        "Str where Printable<T> {\n    display",
        "Str where Different<T> {\n    display",
    ));
    assert!(
        !changed.verify_sources(&original).unwrap()["app.pl"]
            .issues()
            .is_empty()
    );
}
#[test]
fn project_and_source_queries_use_the_same_horn_proof() {
    let mut manifest: serde_json::Value =
        serde_json::from_str(include_str!("../../example/extension/kataron.rules.json")).unwrap();
    manifest["goals"] = json!([["Printable", ["array", ["array", "Int"]]]]);
    let rules = Rules::parse([manifest.to_string().as_bytes()]).unwrap();
    let proof = rules.proofs().unwrap();
    rules.verify(&proof).unwrap();
    let report =
        workspace("use Kataron; def proof10: Printable<ArrayRef<ArrayRef<Int>>> = auto_prove();")
            .analyze();
    assert_eq!(proof[0].steps, report["app.pl"].evidence()[0].steps);
    manifest["goals"] = json!([["Printable", ["array", "Num"]]]);
    assert!(Rules::parse([manifest.to_string().as_bytes()]).is_err());
}
#[test]
fn source_cli_proofs_and_inline_execution_agree() {
    let exe = env!("CARGO_BIN_EXE_kataron");
    let src = "constraints.pl";
    let out = Command::new(exe)
        .current_dir("example/extension")
        .args(["prove", src])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let file = std::env::temp_dir().join(format!("kataron-source-{}.json", std::process::id()));
    fs::write(&file, out.stdout).unwrap();
    let run = || {
        Command::new(exe)
            .current_dir("example/extension")
            .arg("verify")
            .arg(&file)
            .arg(src)
            .output()
            .unwrap()
    };
    assert!(run().status.success());
    fs::write(&file, "{}").unwrap();
    assert!(!run().status.success());
    fs::remove_file(file).unwrap();
    let run = Command::new(exe)
        .current_dir("example/extension")
        .args(["run", "--strict", src])
        .output()
        .unwrap();
    assert_eq!(run.stdout, b"value: 42\n42\n", "{run:?}");
    assert!(run.status.success(), "{run:?}");
}

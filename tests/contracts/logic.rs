use kataron::{
    Workspace,
    rules::{Rules, Term},
};
use serde_json::{Value, json};
use std::{fs, process::Command};

fn project() -> Rules {
    Rules::parse([include_bytes!("../../tests/fixtures/rules/example.json").as_slice()]).unwrap()
}
fn theory(rules: Value, goals: Value) -> Result<Rules, String> {
    let s = json!({"version":2,"rules":rules,"goals":goals}).to_string();
    Rules::parse([s.as_bytes()])
}

#[test]
fn recursion_uses_local_argument_types_and_survives_edits() {
    let mut w = Workspace::default();
    w.set_rules(project());
    let src = r#"my $x: Int | Undef=Local::Nested::first_leaf([[1]]);
        my $y: Str | Undef=Local::Nested::first_leaf([[['hello']]]);
        my $bad: Str | Undef=Local::Nested::first_leaf([1]);"#;
    w.insert("app.pl", src.into());
    let mut state = w.snapshot();
    let issues = &state.reports()["app.pl"].issues();
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].code, "TypeMismatch");
    w.insert(
        "app.pl",
        src.replace("first_leaf([1])", "first_leaf(['ok'])"),
    );
    state.update(&w, "app.pl");
    assert!(state.reports()["app.pl"].issues().is_empty());
}

#[test]
fn reject_circular_or_forged_certificates() {
    let rules = project();
    let original = rules.proofs().unwrap();
    assert_eq!(original.len(), 2);
    rules.verify(&original).unwrap();
    let mut proof = original.clone();
    let last = proof[0].steps.len() - 1;
    proof[0].steps[last].premises[0] = last;
    assert!(rules.verify(&proof).is_err());
    let mut proof = original.clone();
    proof[0].steps[0].rule = None;
    assert!(rules.verify(&proof).is_err());
    let mut proof = original.clone();
    proof[0].steps[last].judgment[1] = Term::from("invented");
    assert!(rules.verify(&proof).is_err());
    let mut proof = original.clone();
    proof[0].steps[last].premises.pop();
    assert!(rules.verify(&proof).is_err());
    assert!(rules.verify(&original[1..]).is_err());
    let mut proof = original.clone();
    proof[1] = proof[0].clone();
    assert!(rules.verify(&proof).is_err());
}

#[test]
fn only_ground_and_justified_conclusions() {
    let cycle = json!([{"name":"loop","body":[["p","?x"]],"head":["p","?x"]}]);
    assert!(theory(cycle.clone(), json!([])).is_ok());
    assert!(theory(cycle, json!([["p", "a"]])).is_err());
    for rules in [
        json!([{"name":"bad","body":[],"head":["p","?x"]}]),
        json!([{"name":"spoof","body":[],"head":["type","0","Str"]}]),
        json!([{"name":"bad","body":[["q","?y"]],"head":["p","?x"]}]),
        json!([{"name":"seed","head":["p","x"],"body":[]},
               {"name":"grow","head":["p",["s","?x"]],"body":[["p","?x"]]}]),
    ] {
        assert!(theory(rules, json!([])).is_err());
    }
    let distinct = json!([{"name":"ab","body":[],"head":["eq","a","b"]},
        {"name":"same","body":[["eq","?x","?x"]],"head":["ok","?x"]}]);
    assert!(theory(distinct, json!([["ok", "a"]])).is_err());
}

#[test]
fn disagreement_is_reported_and_claims_stay_separate() {
    let rules = theory(
        json!([
            {"name":"a","body":[["call","main::f"]],"head":["result","Str"]},
            {"name":"b","body":[["call","main::f"]],"head":["result","Int"]},
            {"name":"local assumption","body":[],"head":["subtype","Int","Str"]}
        ]),
        json!([["subtype", "Int", "Str"]]),
    )
    .unwrap();
    let mut w = Workspace::default();
    w.set_rules(rules);
    w.insert(
        "a.pl",
        "use Kataron; def proof1: IsSubtype<Int, Str> = auto_prove(); f();".into(),
    );
    assert_eq!(
        w.analyze()["a.pl"]
            .issues()
            .iter()
            .map(|d| d.code)
            .collect::<Vec<_>>(),
        ["Unproven", "InvalidDerivation"]
    );
}

#[test]
fn proof_cli_replays_without_running_search() {
    let exe = env!("CARGO_BIN_EXE_kataron");
    let dir = std::env::temp_dir().join(format!("kataron-replay-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let cert = dir.join("cert.json");
    let out = Command::new(exe)
        .current_dir("example/extension")
        .arg("prove")
        .output()
        .unwrap();
    assert!(out.status.success());
    fs::write(&cert, &out.stdout).unwrap();
    let verify = || {
        Command::new(exe)
            .current_dir("example/extension")
            .arg("verify")
            .arg(&cert)
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(verify());
    let mut broken: Value = serde_json::from_slice(&out.stdout).unwrap();
    broken[0]["steps"][0]["rule"] = json!("unknown");
    fs::write(&cert, broken.to_string()).unwrap();
    assert!(!verify());
    // A finite witness still checks when an unrelated rule makes search diverge.
    let theory = json!({"version":2, "goals":[["p","a"]], "rules":[
        {"name":"seed","head":["p","a"],"body":[]},
        {"name":"grow","head":["p",["s","?x"]],"body":[["p","?x"]]}
    ]});
    fs::write(dir.join("kataron.rules.json"), theory.to_string()).unwrap();
    fs::write(
        &cert,
        json!([{"goal":["p","a"],"steps":[
            {"judgment":["p","a"],"rule":"seed","premises":[]}
        ]}])
        .to_string(),
    )
    .unwrap();
    let search = Command::new(exe)
        .current_dir(&dir)
        .arg("prove")
        .output()
        .unwrap();
    assert!(!search.status.success());
    assert!(String::from_utf8_lossy(&search.stderr).contains("depth limit"));
    assert!(
        Command::new(exe)
            .current_dir(&dir)
            .arg("verify")
            .arg(&cert)
            .output()
            .unwrap()
            .status
            .success()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn perl_literal_proofs_agree_with_execution_and_reject_old_decisions() {
    for (value, expr, answer) in [
        ("-3", "$n % 2", "1"),
        ("3", "$n % -2", "-1"),
        ("-4", "$n % -2", "0"),
        ("010", "$n", "8"),
        ("-010", "$n", "-8"),
        ("7", "$n % 010", "7"),
    ] {
        let mut w = Workspace::default();
        let source = format!(
            "def R($n: Int): Prop = {expr} == {answer}; def ok: R({value}) = auto_prove();"
        );
        w.insert("proof.pl", source.clone());
        let r = w.analyze();
        assert!(
            r["proof.pl"].issues().is_empty(),
            "{source} {:?}",
            r["proof.pl"].issues()
        );
        let proofs = r
            .iter()
            .map(|(p, r)| (p.clone(), r.evidence().to_vec()))
            .collect();
        assert!(
            w.verify_sources(&proofs).unwrap()["proof.pl"]
                .issues()
                .is_empty()
        );
        let output = Command::new("perl")
            .args([
                "-e",
                &format!("my $n={value}; exit(({expr} == {answer}) ? 0 : 1)"),
            ])
            .status()
            .unwrap();
        assert!(output.success());
    }
    for (value, expr, answer) in [
        ("-3", "$n % 2", "-1"),
        ("010", "$n", "10"),
        ("1", "$n % 0", "0"),
        ("1", "$n", "08"),
        ("1", "$n % 2", "1_0"),
    ] {
        let mut w = Workspace::default();
        w.insert(
            "proof.pl",
            format!(
                "def R($n: Int): Prop = {expr} == {answer}; def ok: R({value}) = auto_prove();"
            ),
        );
        let r = w.analyze();
        assert!(
            !r["proof.pl"].issues().is_empty(),
            "{value} {expr} {answer}"
        );
        assert!(r["proof.pl"].evidence().is_empty());
    }
    let mut w = Workspace::default();
    w.insert(
        "proof.pl",
        "def R($n: Int): Prop = $n % 2 == -1; def ok: R(-3) = auto_prove();".into(),
    );
    let goal = "R(-3) [$_ % 2 == -1]";
    let old=serde_json::from_value(json!({"proof.pl":[{"span":{"start":37,"end":65},"goal":goal,"steps":[{"judgment":[goal],"rule":"literal decision","premises":[]}]}]})).unwrap();
    assert_eq!(
        w.verify_sources(&old).unwrap()["proof.pl"].issues()[0].code,
        "InvalidProof"
    );
}

#[test]
fn reserved_judgments_have_no_open_rule_fallback() {
    for relation in ["IsEqual", "IsDisjoint", "IsSubtype", "IsSubset"] {
        let row = json!([relation, "Int", "Str"]);
        assert!(theory(json!([{"name":"fake","head":row,"body":[]}]), json!([])).is_err());
        assert!(theory(json!([]), json!([row])).is_err());
        for constructor in ["rule", "goal"] {
            let source =
                format!("package Test; def x = {constructor}(['{relation}', 'Int', 'Str']);");
            assert!(Rules::parse([source.as_bytes()]).is_err());
        }
    }
    let mut w = Workspace::default();
    w.insert(
        "good.pl",
        "def same: IsEqual<Int,Int> = auto_prove(); def apart: IsDisjoint<Int,Str> = auto_prove();"
            .into(),
    );
    let r = w.analyze();
    assert_eq!(r["good.pl"].evidence().len(), 2, "{r:?}");
    for bad in [
        "IsEqual<Int,Str>",
        "IsDisjoint<Int,Int>",
        "IsEqual<Int>",
        "IsDisjoint<Int,Str,Int>",
    ] {
        w.insert("bad.pl", format!("def bad: {bad} = auto_prove();"));
        assert!(!w.analyze()["bad.pl"].issues().is_empty());
    }
}

#[test]
fn refinements_and_impl_use_the_same_integer_evidence_as_proofs() {
    for (source, ok) in [
        ("my $a: Int { $_ == 8 } = 010;", true),
        ("my $a: Int { $_ == 10 } = 010;", false),
        (
            "def R($n: Int): Prop = $n % 2 == 1; impl R(-3) = auto_prove();",
            true,
        ),
        (
            "use integer; def R($n: Int): Prop = $n % 2 == 1; def p: R(-3) = auto_prove();",
            false,
        ),
        ("use integer; my $a: Int { $_ % 2 == 1 } = -3;", false),
    ] {
        let mut w = Workspace::default();
        w.insert("proof.pl", source.into());
        let r = w.analyze();
        assert_eq!(r["proof.pl"].issues().is_empty(), ok, "{source} {r:?}");
    }
}

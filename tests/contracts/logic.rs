use kataron::{
    Workspace,
    rules::{Rules, Term},
};
use serde_json::{Value, json};
use std::{fs, process::Command};

fn project() -> Rules {
    Rules::parse([include_bytes!("../../example/extension/kataron.rules.json").as_slice()]).unwrap()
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

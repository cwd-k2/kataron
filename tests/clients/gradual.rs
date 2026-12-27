//! Exercise gradual adoption through the public CLI, including its exit status.
use serde_json::Value;
use std::{fs, path::PathBuf, process::Command};

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("kataron-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn write(&self, path: &str, contents: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    fn check(&self, options: &[&str], status: i32) -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_kataron"))
            .current_dir(&self.0)
            .args(["check", "--json", "--no-project-rules"])
            .args(options)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(status), "{options:?}: {out:?}");
        if status == 2 {
            assert!(out.stdout.is_empty() && !out.stderr.is_empty());
            return Value::Null;
        }
        serde_json::from_slice(&out.stdout).unwrap()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_strict_body_keeps_legacy_neighbors_and_callers_in_the_solve() {
    let p = Project::new("body");
    p.write(
        "lib/Invoice.pm",
        r#"package Invoice;
sub legacy { missing() }
{
    use Kataron;
    sub total($n: Int): Int { $n * 2 }
}
1;"#,
    );
    p.write("order.pl", "use Invoice; my $total = Invoice::total(21);");
    let selected = ["--strict-sub", "Invoice::total", "--types"];
    let report = p.check(&selected, 0);
    assert_eq!(report["files"], 2);
    assert_eq!(report["unchecked"], 1);
    assert_eq!(report["diagnostics"][0]["severity"], "hint");
    assert_eq!(
        report["types"],
        p.check(&["--strict", "--types"], 1)["types"]
    );
    p.check(&["--strict-path", "lib/Invoice.pm"], 1);
    p.check(
        &[
            "--strict-sub",
            "Invoice::legacy",
            "--strict-sub",
            "Invoice::total",
        ],
        1,
    );

    p.write(
        "order.pl",
        "use Invoice; my $total = Invoice::total('bad');",
    );
    let broken = p.check(&selected, 1);
    assert_eq!(broken["errors"], 1);
    assert!(
        broken["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["file"].as_str().unwrap().ends_with("order.pl")
                && d["code"] == "TypeMismatch")
    );
}

#[test]
fn paths_are_component_scoped_and_never_add_inputs() {
    let p = Project::new("paths");
    p.write(
        "lib/New/Feature.pm",
        "package New::Feature; sub add { 42 } 1;",
    );
    p.write(
        "lib/Newer/Old.pm",
        "package Newer::Old; sub pending { missing() } 1;",
    );
    let report = p.check(&["--strict-path", "lib/./New"], 0);
    assert_eq!(report["unchecked"], 1);
    p.check(
        &["--strict-path", "lib/New", "--strict-path", "lib/Newer"],
        1,
    );
    p.check(&["--strict-path", "lib/Newer", "lib/New"], 2);
    p.check(&["--strict-path", "typo"], 2);
    p.check(&["--strict-sub", "New::Feature::absent"], 2);
    p.check(&["--strict-sub", "New::Feature::add", "--strict"], 2);
}

#[test]
fn baseline_follows_a_checkout_but_never_waives_selected_code_or_new_call_errors() {
    let old = Project::new("before");
    let now = Project::new("after");
    for p in [&old, &now] {
        p.write("lib/Old.pm", "package Old; sub pending { missing() } 1;");
        p.write(
            "lib/Fee.pm",
            "package Fee; sub rate($n: Int): Int { $n } 1;",
        );
        p.write("order.pl", "use Fee; my $rate = Fee::rate(21);");
        p.write("legacy.pl", "my $old: Int = 'bad';");
    }
    let before = old.check(&[], 1);
    now.write("before.json", &before.to_string());
    let options = ["--baseline", "before.json", "--strict-path", "lib/Fee.pm"];
    let clean = now.check(&options, 0);
    assert_eq!(clean["existing"], 2);
    assert_eq!(clean["errors"], 0);
    assert!(
        clean["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .all(|d| d["existing"] == true)
    );

    for selector in [
        ["--strict-sub", "Old::pending"],
        ["--strict-path", "legacy.pl"],
    ] {
        let report = now.check(&["--baseline", "before.json", selector[0], selector[1]], 1);
        assert_eq!(report["errors"], 1);
        assert_eq!(report["existing"], 1);
    }

    // Fix one old error and break an unchanged caller. The net count is zero.
    now.write("legacy.pl", "my $old: Int = 1;");
    now.write(
        "lib/Fee.pm",
        "package Fee; sub rate($n: Str): Str { $n } 1;",
    );
    let broken = now.check(&options, 1);
    assert_eq!(broken["errors"], 1);
    assert_eq!(broken["existing"], 1);
    let problem = broken["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["severity"] == "error")
        .unwrap();
    assert!(problem["file"].as_str().unwrap().ends_with("order.pl"));
    assert!(problem["origin"].as_str().unwrap().contains("Fee::rate"));
    now.write(
        "lib/Fee.pm",
        "package Fee; sub rate($n: Int): Int { $n } 1;",
    );
    now.check(&options, 0);
}

#[test]
fn a_new_unchecked_call_is_not_an_existing_hint_at_the_same_position() {
    let p = Project::new("baseline");
    p.write("old.pl", "before();");
    p.write("before.json", &p.check(&[], 0).to_string());
    p.write("old.pl", "latest();");
    let report = p.check(&["--baseline", "before.json"], 1);
    assert_eq!(report["errors"], 1);
    assert_eq!(report["unchecked"], 1);
    p.write("before.json", "{}");
    p.check(&["--baseline", "before.json"], 2);
}

#[test]
fn a_sidecar_cannot_move_the_selected_body_out_of_its_source_file() {
    let p = Project::new("sidecar");
    p.write("Legacy.pt", "package Legacy; sub load(): Int;");
    let options = ["--strict-sub", "Legacy::load"];
    p.check(&options, 2);
    p.write(
        "Legacy.pm",
        "package Legacy; sub load { my $ignored = missing(); 42 } 1;",
    );
    let report = p.check(&options, 1);
    let issue = &report["diagnostics"][0];
    assert!(issue["file"].as_str().unwrap().ends_with("Legacy.pm"));
    assert_eq!(issue["code"], "Unchecked");
    assert_eq!(issue["severity"], "error");
}

#[test]
fn prove_plugin_checks_without_a_baseline_and_detects_new_caller_errors() {
    let p = Project::new("prove-plugin");
    let module = include_str!("../../example/prove/lib/App/Prove/Plugin/KataronShard.pm");
    let file = "lib/App/Prove/Plugin/KataronShard.pm";
    p.write(
        "lib/App/Prove.pt",
        include_str!("../../example/prove/lib/App/Prove.pt"),
    );
    p.write(file, module);
    let checked = p.check(&["--strict", "--types"], 0);
    assert_eq!(checked["unchecked"], 0);
    assert!(checked["types"].as_array().unwrap().iter().all(|t| {
        let ty = t["type"].as_str().unwrap();
        !ty.contains("Unchecked") && !ty.contains("Any")
    }));
    p.write(
        "caller.pl",
        "my $shard = App::Prove::Plugin::KataronShard::partition(['a.t'],1,1);",
    );
    let baseline = p.check(&["--strict-path", file], 0);
    p.write("before.json", &baseline.to_string());
    p.write(file, &module.replace("$part: Int", "$part: Str"));
    let bad = p.check(&["--strict-path", file, "--baseline", "before.json"], 1);
    assert!(
        bad["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["file"].as_str().unwrap().ends_with("caller.pl")
                && d["code"] == "TypeMismatch")
    );
    p.write(file, module);
    p.check(&["--strict-path", file, "--baseline", "before.json"], 0);
}

#[test]
fn first_example_keeps_plain_perl_running_when_a_contract_is_added_or_removed() {
    let project = Project::new("first");
    let client = include_str!("../../example/first/show.pl");
    let contract = include_str!("../../example/first/lib/Ticket.pt");
    project.write(
        "lib/Ticket.pm",
        include_str!("../../example/first/lib/Ticket.pm"),
    );
    let run = |expected: &[u8]| {
        let output = Command::new("perl")
            .current_dir(&project.0)
            .args(["-Ilib", "show.pl"])
            .env_remove("PERL5OPT")
            .env_remove("PERL5LIB")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, expected);
    };
    let args = ["--root", ".", "--types", "--strict"];
    project.write("show.pl", client);
    run(b"job-42\n");
    let plain = project.check(&args, 0);
    assert!(
        plain["types"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["name"] == "label" && s["type"].as_str().unwrap().contains("Unchecked"))
    );
    project.write("lib/Ticket.pt", contract);
    run(b"job-42\n");
    let typed = project.check(&args, 0);
    assert_eq!(typed["files"], 3);
    assert!(
        typed["types"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| !s["type"].as_str().unwrap().contains("Unchecked"))
    );
    project.write("show.pl", &client.replace("42", "'oops'"));
    let broken = project.check(&args, 1);
    assert_eq!(broken["diagnostics"][0]["code"], "TypeMismatch");
    assert!(
        broken["diagnostics"][0]["file"]
            .as_str()
            .unwrap()
            .ends_with("show.pl")
    );
    run(b"job-oops\n");
    project.write("show.pl", client);
    assert_eq!(project.check(&args, 0), typed);
    fs::remove_file(project.0.join("lib/Ticket.pt")).unwrap();
    assert_eq!(project.check(&args, 0), plain);
}

#[test]
fn moved_baselines_require_unique_unchanged_statements_and_the_same_package() {
    let p = Project::new("moves");
    let old = "package App;\nsub legacy { missing(1) }\nsub other { 1 }";
    p.write("App.pm", old);
    p.write("plain.json", &p.check(&[], 0).to_string());
    let base = p.check(&["--baseline-moves"], 0);
    assert_eq!(base["diagnostics"][0]["anchor"]["unique"], true);
    p.write("old.json", &base.to_string());
    let compare = ["--baseline-moves", "--baseline", "old.json"];
    p.check(&["--baseline-moves", "--baseline", "plain.json"], 2);
    let moved = format!("# inserted above\n{old}");
    p.write("App.pm", &moved);
    assert_eq!(p.check(&compare, 0)["existing"], 1);
    p.check(&["--baseline", "old.json"], 1);
    p.check(
        &[
            "--baseline-moves",
            "--baseline",
            "old.json",
            "--strict-sub",
            "App::legacy",
        ],
        1,
    );
    for changed in [
        old.replace("missing(1)", "missing(2)"),
        moved.replace("App", "New"),
        moved.replace("sub legacy", "sub changed"),
    ] {
        p.write("App.pm", &changed);
        let broken = p.check(&compare, 1);
        assert_eq!(broken["errors"], 1);
    }
    p.write("App.pm", "missing(1);\nmissing(1);");
    let repeated = p.check(&["--baseline-moves"], 0);
    assert_eq!(repeated["diagnostics"][0]["anchor"]["unique"], false);
    p.write("old.json", &repeated.to_string());
    p.write("App.pm", "\n\nmissing(1);\nmissing(1);");
    assert_eq!(p.check(&compare, 1)["errors"], 2);
}

#[test]
fn psgi_entries_are_scanned_and_use_the_same_adjacent_contract() {
    let p = Project::new("entry");
    p.write(
        "app.psgi",
        "sub status { 'bad' } sub { [status(), [], []] };",
    );
    p.write("app.pt", "package main; sub status(): Int;");
    for args in [vec!["--strict"], vec!["--strict", "app.psgi"]] {
        let report = p.check(&args, 1);
        assert_eq!(report["files"], 2);
        assert_eq!(report["diagnostics"][0]["code"], "TypeMismatch");
    }
}

#[test]
fn plain_perl_parcel_service_checks_its_entry_and_implementation() {
    let output = Command::new(env!("CARGO_BIN_EXE_kataron"))
        .args([
            "check",
            "--strict",
            "--json",
            "--types",
            "--no-project-rules",
            "example/parcel",
        ])
        .output()
        .unwrap();
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(output.status.success(), "{:?}", result["diagnostics"]);
    assert_eq!(result["files"], 21);
    assert_eq!(result["unchecked"], 0);
    assert!(result["types"].as_array().unwrap().iter().all(|item| {
        let ty = item["type"].as_str().unwrap();
        !ty.contains("Unchecked") && !ty.contains("Any")
    }));
}

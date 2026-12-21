use serde_json::json;
use std::{fs, path::Path, process::Command};
use typist::{Workspace, rules::Rules};

fn rules(data: &str) -> Rules {
    Rules::parse([data.as_bytes()]).unwrap()
}
fn project() -> Rules {
    rules(include_str!("../typist.rules.json"))
}
fn codes(w: &Workspace) -> Vec<&'static str> {
    w.analyze()
        .values()
        .flat_map(|r| r.issues.iter().map(|d| d.code))
        .collect()
}

#[test]
fn no_implicit_framework_and_third_party_field_syntax() {
    let mut w = Workspace::default();
    w.insert(
        "Model.pm",
        "package Model; use My::Record; column count => (mode=>'open', kind=>'whole', needed=>1);"
            .into(),
    );
    w.insert(
        "x.pl",
        "my $m=Model->build(count=>1); my $n :Sig(Int)=$m->count; $m->count(2);".into(),
    );
    assert!(codes(&w).contains(&"Unchecked"));
    let mut snapshot = w.snapshot();
    let data = json!({"version":1,"rules":[{"module":"My::Record","kind":"field","name":"column","constructor":"build",
        "type_key":"kind","access_key":"mode","required_key":"needed","read":"fixed","write":"open","literals":{"whole":"Int"}}]});
    w.set_rules(rules(&data.to_string()));
    assert!(!snapshot.update(&w, "Model.pm"));
    assert!(codes(&w).is_empty(), "{:?}", w.analyze());
    w.insert(
        "x.pl",
        "my $m=Model->build(); $m->count('bad'); Model->new(count=>1);".into(),
    );
    assert_eq!(codes(&w), ["MissingField", "TypeMismatch", "Unchecked"]);
    w.set_rules(Rules::default());
    w.insert(
        "Model.pm",
        "package Model; use Moo; has count => (is=>'rw', isa=>moo_isa('Int'));".into(),
    );
    assert!(codes(&w).contains(&"Unchecked"));
}
#[test]
fn alias_literal_dispatch_parametric_calls_and_effects() {
    let mut w = Workspace::default();
    w.set_rules(project());
    w.insert(
        "a.pl",
        r#"use Local::Settings qw(Count setting first);
        sub f :Sig(-> Count ![]) () { setting('port') }
        my $host :Sig(Str) = setting('host');
        my $port :Sig(Count) = Local::Settings::setting('port');
        my $a :Sig(Int?)=first([1,2]);
        my $b :Sig(Str?)=first(['hello']);
        my $bad :Sig(Str)=setting('port');
        my $wrong :Sig(Str?)=first([1,2]);
        setting($dynamic);
        setting('other');"#
            .into(),
    );
    assert_eq!(
        codes(&w),
        ["TypeMismatch", "TypeMismatch", "Unchecked", "Unchecked"],
        "{:?}",
        w.analyze()
    );
}
#[test]
fn explicit_contracts_win_and_conflicting_models_fail() {
    let mut w = Workspace::default();
    w.set_rules(project());
    w.insert("a.pl","package Local::Settings; sub setting :Sig(Str -> Str) ($key) {'x'} my $x :Sig(Int)=setting('port');".into());
    assert_eq!(codes(&w), ["TypeMismatch"]);
    let src = include_bytes!("../typist.rules.json").as_slice();
    assert!(Rules::parse([src, src]).is_ok());
    let other=br#"{"version":1,"rules":[{"kind":"type","module":"Local::Settings","name":"Count","type":"Str"}]}"#;
    assert!(Rules::parse([src, other]).is_err());
    for invalid in [
        r#"{"version":42,"rules":[]}"#,
        r#"{"version":1,"rules":[{"kind":"run","script":"die"}]}"#,
        r#"{"version":1,"rules":[{"kind":"call","module":"A","name":"f","signature":"-> Int","when":[0,"v"]}]}"#,
        r#"{"version":1,"rules":[{"kind":"call","module":"A","name":"f","signature":"-> Int","extra":"oops"}]}"#,
        r#"{"version":1,"rules":[{"kind":"type","module":"A","name":"Int","type":"Str"}]}"#,
    ] {
        assert!(Rules::parse([invalid.as_bytes()]).is_err(), "{invalid}");
    }
}

#[test]
fn perl_generates_manifest_and_passes_live_rules_to_check() {
    let dir = std::env::temp_dir().join(format!("typist-model-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let manifest = dir.join("manual.json");
    let p = Command::new("perl")
        .args(["-Ilib", "typist.rules.pl"])
        .arg(&manifest)
        .output()
        .unwrap();
    assert!(p.status.success(), "{p:?}");
    assert_eq!(
        fs::read(&manifest).unwrap(),
        include_bytes!("../typist.rules.json")
    );
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("lib");
    let cli = env!("CARGO_BIN_EXE_typist-check");
    let script = dir.join("app.pl");
    for (actual, ok) in [("Int", true), ("Str", false)] {
        fs::write(
            &script,
            format!(
                r#"use v5.40;
use Typist -check;
use Typist::Rules qw(call_rule);
BEGIN {{
    my %schema = (port => 'Int');
    for my $key (keys %schema) {{
        call_rule 'Local::Settings', 'setting', "Str -> $schema{{$key}}", when => [0,$key];
    }}
}}
my $n :Sig({actual}) = Local::Settings::setting('port');
"#
            ),
        )
        .unwrap();
        let live = Command::new("perl")
            .current_dir(&dir)
            .arg("-I")
            .arg(&lib)
            .arg("-c")
            .arg(&script)
            .env("TYPIST_CHECK_BIN", cli)
            .output()
            .unwrap();
        assert_eq!(live.status.success(), ok, "{live:?}");
        let saved = Command::new(cli)
            .current_dir(&dir)
            .arg("--rules")
            .arg(&manifest)
            .arg(&script)
            .output()
            .unwrap();
        assert_eq!(saved.status.success(), ok, "{saved:?}");
        assert_eq!(live.stdout, saved.stdout);
        if !ok {
            assert!(String::from_utf8_lossy(&live.stdout).contains("TypeMismatch"))
        }
        assert!(!dir.join("typist.rules.json").exists());
    }
    fs::write(dir.join("typist.rules.json"), "{}").unwrap();
    let status = Command::new(cli)
        .current_dir(&dir)
        .arg(&script)
        .output()
        .unwrap();
    assert_eq!(status.status.code(), Some(2));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn user_adapter_registers_consumer_source_during_compilation() {
    let dir = std::env::temp_dir().join(format!("typist-provider-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("Schema.pm"),
        r#"
package Schema;
use v5.40;
use Typist::Rules -adapter, qw(field_rule);
BEGIN {
    field_rule 'Schema', 'column',
        constructor => 'build', type_key => 'kind', literals => {whole => 'Int'},
        access_key => 'mode', read => 'fixed', write => 'open', required_key => 'needed';
}
1;
"#,
    )
    .unwrap();
    fs::write(
        dir.join("Model.pm"),
        r#"package Model;
use v5.40;
use Schema;
sub column (@args) {}
column count => (mode=>'open', kind=>'whole', needed=>1);
1;
"#,
    )
    .unwrap();
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("lib");
    for (arg, ok) in [("count=>2", true), ("count=>'bad'", false)] {
        fs::write(
            dir.join("main.pl"),
            format!("use v5.40; use Typist -check; use Model; my $m = Model->build({arg});"),
        )
        .unwrap();
        let status = Command::new("perl")
            .current_dir(&dir)
            .arg("-I")
            .arg(&lib)
            .args(["-I.", "-c", "main.pl"])
            .env("TYPIST_CHECK_BIN", env!("CARGO_BIN_EXE_typist-check"))
            .output()
            .unwrap();
        assert_eq!(status.status.success(), ok, "{status:?}");
        if !ok {
            assert!(
                String::from_utf8_lossy(&status.stdout).contains("TypeMismatch"),
                "{status:?}"
            );
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

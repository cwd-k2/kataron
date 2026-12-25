use kataron::Workspace;
use std::process::Command;
const LIB: &str = include_str!("../example/extension/NetworkTypes.pm");
fn setup(src: &str) -> Workspace {
    let mut ws = Workspace::default();
    ws.set_rules(
        kataron::rules::Rules::parse([
            include_bytes!("../example/extension/kataron.rules.json").as_slice()
        ])
        .unwrap(),
    );
    ws.insert("a.pl", src.into());
    ws.insert("NetworkTypes.pm", LIB.into());
    ws
}
fn codes(ws: &Workspace) -> Vec<&'static str> {
    let reports = ws.analyze();
    for (file, report) in &reports {
        if file != "a.pl" {
            assert!(report.issues().is_empty(), "{file}: {:?}", report.issues());
        }
    }
    reports["a.pl"].issues().iter().map(|d| d.code).collect()
}
#[test]
fn refinement_checks_do_not_execute_providers() {
    let mut ws = setup(
        "use NetworkTypes qw(Port SystemPort); use Other qw(OtherPort); sub f($p: Port): Num { $p } my $p: SystemPort=22; f($p); f(80); f(0); f(65536); f('bad');",
    );
    ws.insert("Other.pm","package Other; our @EXPORT_OK=qw(OtherPort); def OtherPort: Type = Int { die 'not executed' };".into());
    assert_eq!(codes(&ws), ["TypeMismatch"; 3]);
}
#[test]
fn source_obligations_require_positive_evidence() {
    let ws = setup(
        r#"use NetworkTypes qw(Port SystemPort MaybePort);
        use Kataron;
        def proof1: IsSubtype<SystemPort, Num> = auto_prove();
        def proof2: IsSubtype<MaybePort, Num | Undef> = auto_prove();
        def proof3: IsSubtype<Port, SystemPort> = auto_prove();
        def proof4: IsSubtype<Int, Port> = auto_prove();
        def proof5: IsSubtype<MaybePort, Int> = auto_prove();
        def proof6: IsSubtype<ArrayRef<Int>, ArrayRef<Int>> = auto_prove();
        def proof7: IsSubtype<Unknown, Any> = auto_prove();
"#,
    );
    assert_eq!(
        codes(&ws),
        ["Unproven", "Unproven", "Unproven", "InvalidType"]
    );
}
#[test]
fn library_edits_invalidate_consumers() {
    let mut ws = setup("use NetworkTypes qw(Port); my $p: Port = 3; my $n: Int = $p;");
    let mut s = ws.snapshot();
    assert!(s.reports()["a.pl"].issues().is_empty());
    ws.insert(
        "NetworkTypes.pm",
        LIB.replace("= Int { IsPort($_) }", "= Str"),
    );
    assert!(!s.update(&ws, "NetworkTypes.pm"));
    assert_eq!(s.reports()["a.pl"].issues().len(), 2);
    ws.insert("NetworkTypes.pm", "package NetworkTypes; 1;".into());
    assert!(!s.update(&ws, "NetworkTypes.pm"));
    assert_eq!(s.reports()["a.pl"].issues()[0].code, "InvalidType");
}
#[test]
fn classes_check_construction_getters_and_setters() {
    let mut ws = setup(
        r#"use NetworkTypes qw(Port);
        my $e = Endpoint->new(port => 80);
        my $s = Service->new(port => $e->port);
        my $n: Int = $s->port;
        $e->port(443);
        Endpoint->new();
        Endpoint->new(port => 'oops');
        $e->port('bad');
        $s->port(1);
        my $bad: Str = $e->port;"#,
    );
    ws.insert(
        "Endpoint.pm",
        include_str!("../example/extension/Endpoint.pm").into(),
    );
    ws.insert(
        "Service.pm",
        include_str!("../example/extension/Service.pm").into(),
    );
    assert_eq!(
        codes(&ws),
        [
            "MissingField",
            "TypeMismatch",
            "TypeMismatch",
            "ArityMismatch",
            "TypeMismatch"
        ]
    );
    let r = ws.analyze();
    assert!(
        r["a.pl"]
            .symbols()
            .iter()
            .any(|s| s.name == "port" && s.def.file == "Endpoint.pm")
    );
}
#[test]
fn native_mouse_optional_and_dynamic_moo() {
    let mut ws = setup("my $c = Config->new(); my $s: Int | Undef=$c->port; my $n: Int=$c->port;");
    ws.insert(
        "C.pm",
        "package Config; use Mouse; has 'port' => (is=>'ro', isa=>'Int');".into(),
    );
    assert_eq!(codes(&ws), ["TypeMismatch"]);
    let ws = setup("package Thing; use Moo; has x=>(is=>'rw', isa=>sub { die unless $_[0] });");
    assert_eq!(codes(&ws), ["Unchecked"]);
}
#[test]
fn cli_checks_propositions_in_imported_libraries() {
    let path = std::env::temp_dir().join(format!("kataron-claim-{}.pl", std::process::id()));
    for (from, to, ok) in [("Port", "Int", true), ("Int", "Port", false)] {
        std::fs::write(
            &path,
            format!(
                "use v5.40; use Kataron; use NetworkTypes qw(Port); def proof8: IsSubtype<{from}, {to}> = auto_prove();"
            ),
        )
        .unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_kataron"))
            .arg("check")
            .arg(&path)
            .arg("example/extension/NetworkTypes.pm")
            .output()
            .unwrap();
        assert_eq!(out.status.success(), ok, "{out:?}");
        if !ok {
            assert!(
                String::from_utf8_lossy(&out.stdout).contains("Unproven"),
                "{out:?}"
            );
        }
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn arithmetic_forgets_evidence() {
    let ws = setup(
        "use NetworkTypes qw(Port); my $p: Port=65535; my $n: Int=$p+1; my $x: Port=$p+1; my $y: Port=-$p;",
    );
    assert_eq!(codes(&ws), ["Unproven", "Unproven"]);
}

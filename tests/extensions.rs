use std::process::Command;
use typist::Workspace;
const LIB: &str = include_str!("../example/extension/NetworkTypes.pm");
fn setup(src: &str) -> Workspace {
    let mut ws = Workspace::default();
    ws.set_rules(
        typist::rules::Rules::parse([include_bytes!("../typist.rules.json").as_slice()]).unwrap(),
    );
    ws.insert("a.pl", src.into());
    ws.insert("NetworkTypes.pm", LIB.into());
    ws
}
fn codes(ws: &Workspace) -> Vec<&'static str> {
    let reports = ws.analyze();
    for (file, report) in &reports {
        if file != "a.pl" {
            assert!(report.issues.is_empty(), "{file}: {:?}", report.issues);
        }
    }
    reports["a.pl"].issues.iter().map(|d| d.code).collect()
}
#[test]
fn refinement_is_opaque_and_nominal() {
    let mut ws = setup(
        r#"use NetworkTypes qw(Port SystemPort);
        use Other qw(OtherPort);
        sub f :Sig(Port -> Num) ($p){$p}
        f(Port(80)); f(SystemPort(22)); f(80); f(OtherPort(80)); Port('bad');
        my $n :Sig(Int) = Port(0);"#,
    );
    ws.insert("Other.pm","package Other; use Typist::Library; BEGIN { refine OtherPort => 'Int', sub { die 'not executed' }; }".into());
    assert_eq!(codes(&ws), ["TypeMismatch", "TypeMismatch", "TypeMismatch"]);
}
#[test]
fn closed_obligations_are_not_gradual_compatibility() {
    let ws = setup(
        r#"use NetworkTypes qw(Port SystemPort MaybePort);
        BEGIN {
            assert_subtype 'SystemPort' => 'Num';
            assert_subtype 'MaybePort' => 'Num?';
            assert_subtype 'Port' => 'SystemPort';
            assert_subtype 'Int' => 'Port';
            assert_subtype 'MaybePort' => 'Int';
            assert_subtype 'ArrayRef[Int]' => 'ArrayRef[Int]';
            assert_subtype 'Unknown' => 'Any';
            assert_subtype 'Int' => $dynamic;
            if (1) { assert_subtype 'Int' => 'Str' }
        }"#,
    );
    assert_eq!(
        codes(&ws),
        [
            "UnprovenSubtype",
            "UnprovenSubtype",
            "UnprovenSubtype",
            "UnsupportedClaim",
            "InvalidClaim",
            "InvalidClaim",
            "InvalidClaim"
        ]
    );
}
#[test]
fn library_edits_invalidate_consumers() {
    let mut ws = setup("use NetworkTypes qw(Port); my $n :Sig(Int) = Port(3);");
    let mut s = ws.snapshot();
    assert!(s.reports["a.pl"].issues.is_empty());
    ws.insert("NetworkTypes.pm", LIB.replace("'Int'", "'Str'"));
    assert!(!s.update(&ws, "NetworkTypes.pm"));
    assert_eq!(s.reports["a.pl"].issues.len(), 2);
    ws.insert("NetworkTypes.pm", "package NetworkTypes; 1;".into());
    assert!(!s.update(&ws, "NetworkTypes.pm"));
    assert_eq!(s.reports["a.pl"].issues[0].code, "Unchecked");
}
#[test]
fn classes_check_construction_getters_and_setters() {
    let mut ws = setup(
        r#"use NetworkTypes qw(Port);
        my $e = Endpoint->new(port => Port(80));
        my $s = Service->new(port => $e->port);
        my $n :Sig(Int) = $s->port;
        $e->port(Port(443));
        Endpoint->new();
        Endpoint->new(port => 'oops');
        $e->port('bad');
        $s->port(Port(1));
        my $bad :Sig(Str) = $e->port;"#,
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
            .symbols
            .iter()
            .any(|s| s.name == "port" && s.def.file == "Endpoint.pm")
    );
}
#[test]
fn native_mouse_optional_and_dynamic_moo() {
    let mut ws =
        setup("my $c = Config->new(); my $s :Sig(Int?)=$c->port; my $n :Sig(Int)=$c->port;");
    ws.insert(
        "C.pm",
        "package Config; use Mouse; has 'port' => (is=>'ro', isa=>'Int');".into(),
    );
    assert_eq!(codes(&ws), ["TypeMismatch"]);
    let ws = setup("package Thing; use Moo; has x=>(is=>'rw', isa=>sub { die unless $_[0] });");
    assert_eq!(codes(&ws), ["Unchecked"]);
}
#[test]
fn real_perl_compile_checks_claims_in_imported_libraries() {
    let path = std::env::temp_dir().join(format!("typist-claim-{}.pl", std::process::id()));
    for (from, to, ok) in [("Port", "Int", true), ("Int", "Port", false)] {
        std::fs::write(&path,format!("use v5.40; use Typist -check; use NetworkTypes qw(Port); BEGIN {{ assert_subtype '{from}' => '{to}' }}")).unwrap();
        let out = Command::new("perl")
            .args(["-Ilib", "-Iexample/extension", "-c"])
            .arg(&path)
            .env("TYPIST_CHECK_BIN", env!("CARGO_BIN_EXE_typist-check"))
            .output()
            .unwrap();
        assert_eq!(out.status.success(), ok, "{out:?}");
        if !ok {
            assert!(
                String::from_utf8_lossy(&out.stdout).contains("UnprovenSubtype"),
                "{out:?}"
            );
        }
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn arithmetic_forgets_evidence() {
    let ws = setup(
        "use NetworkTypes qw(Port); my $p=Port(10); my $n :Sig(Int)=$p+1; my $x :Sig(Port)=$p+1; my $y :Sig(Port)=-$p;",
    );
    assert_eq!(codes(&ws), ["TypeMismatch", "TypeMismatch"]);
}

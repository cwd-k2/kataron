use kataron::Workspace;
use std::process::Command;
const LIB: &str = include_str!("../example/extension/NetworkTypes.pm");
fn setup(src: &str) -> Workspace {
    let mut ws = Workspace::default();
    ws.set_rules(
        kataron::rules::Rules::parse([include_bytes!("../kataron.rules.json").as_slice()]).unwrap(),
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
        sub f :T(Port -> Num) ($p){$p}
        f(Port(80)); f(SystemPort(22)); f(80); f(OtherPort(80)); Port('bad');
        my $n :T(Int) = Port(0);"#,
    );
    ws.insert("Other.pm","package Other; use Kataron::Library; BEGIN { refine OtherPort => 'Int', sub { die 'not executed' }; }".into());
    assert_eq!(codes(&ws), ["TypeMismatch", "TypeMismatch", "TypeMismatch"]);
}
#[test]
fn source_obligations_require_positive_evidence() {
    let ws = setup(
        r#"use NetworkTypes qw(Port SystemPort MaybePort);
        BEGIN {
            prove 'SystemPort <: Num';
            prove 'MaybePort <: Num?';
            prove 'Port <: SystemPort';
            prove 'Int <: Port';
            prove 'MaybePort <: Int';
            prove '[Int] <: [Int]';
            prove 'Unknown <: Any';
            prove $dynamic;
            if (1) { prove 'Int <: Str' }
        }"#,
    );
    assert_eq!(
        codes(&ws),
        [
            "Unproven",
            "Unproven",
            "Unproven",
            "InvalidClaim",
            "InvalidClaim",
            "InvalidClaim"
        ]
    );
}
#[test]
fn library_edits_invalidate_consumers() {
    let mut ws = setup("use NetworkTypes qw(Port); my $n :T(Int) = Port(3);");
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
        my $n :T(Int) = $s->port;
        $e->port(Port(443));
        Endpoint->new();
        Endpoint->new(port => 'oops');
        $e->port('bad');
        $s->port(Port(1));
        my $bad :T(Str) = $e->port;"#,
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
    let mut ws = setup("my $c = Config->new(); my $s :T(Int?)=$c->port; my $n :T(Int)=$c->port;");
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
    let path = std::env::temp_dir().join(format!("kataron-claim-{}.pl", std::process::id()));
    for (from, to, ok) in [("Port", "Int", true), ("Int", "Port", false)] {
        std::fs::write(&path,format!("use v5.40; use Kataron -check; use NetworkTypes qw(Port); BEGIN {{ prove '{from} <: {to}' }}")).unwrap();
        let out = Command::new("perl")
            .args(["-Ilib", "-Iexample/extension", "-c"])
            .arg(&path)
            .env("KATARON_CHECK_BIN", env!("CARGO_BIN_EXE_kataron-check"))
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
        "use NetworkTypes qw(Port); my $p=Port(10); my $n :T(Int)=$p+1; my $x :T(Port)=$p+1; my $y :T(Port)=-$p;",
    );
    assert_eq!(codes(&ws), ["TypeMismatch", "TypeMismatch"]);
}

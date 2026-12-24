use kataron::{Workspace, types::Ty};
fn report(s: &str) -> kataron::Report {
    let mut ws = Workspace::default();
    ws.insert("a", s.into());
    ws.analyze().remove("a").unwrap()
}
fn codes(s: &str) -> Vec<&'static str> {
    report(s).issues.iter().map(|x| x.code).collect()
}
#[test]
fn shared_operators() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../t/fixtures/scalar-operators.json")).unwrap();
    for case in fixture["cases"].as_array().unwrap() {
        let mut s = String::new();
        for (k, v) in fixture["variables"].as_object().unwrap() {
            s.push_str(&format!(
                "my {k} :T({}) = {}; ",
                v.as_str().unwrap(),
                if v == "Int" { "2" } else { "0.5" }
            ))
        }
        let start = s.len();
        s.push_str(case["expr"].as_str().unwrap());
        let end = s.len();
        s.push(';');
        let r = report(&s);
        let ty = r
            .expressions
            .iter()
            .find(|(range, _)| *range == (start..end))
            .map(|(_, t)| t.to_string());
        assert_eq!(ty.as_deref(), case["type"].as_str(), "{s} {r:?}");
    }
}
#[test]
fn nullable_and_arity() {
    let s = r#"use Kataron; sub port :T(Int? -> Int) ($n){ $n // 80 } port(0); port(undef); port("no"); port();"#;
    assert_eq!(
        codes(s),
        ["TypeMismatch", "ArityMismatch"],
        "{:?}",
        report(s)
    );
    assert!(
        codes(r#"sub port :T(Int? -> Int) ($n=undef) {return 80 unless defined $n; $n} port();"#)
            .is_empty()
    );
}
#[test]
fn explicit_and_implicit() {
    assert_eq!(
        codes("sub a :T(-> Int) () {3 / 2} sub b :T(-> Int) () {return 3 / 2}"),
        ["TypeMismatch", "TypeMismatch"]
    );
    assert_eq!(codes("sub c :T(-> Int) () {return (1,2)}"), ["ResultCount"]);
}
#[test]
fn generic() {
    assert_eq!(
        codes("sub id :T(t -> t) ($x){ $x } my $a :T(Str) = id(4); my $b :T(Str)=id('hello');"),
        ["TypeMismatch"]
    );
    assert_eq!(codes("sub bad :T(t -> t) ($x){1}"), ["TypeMismatch"]);
}
#[test]
fn arrays() {
    let s = "my $x :T([Int])=[1]; my $y :T([Num])=$x; push @$x, 1.5; my $z :T(Int)=$x->[42];";
    assert_eq!(
        codes(s),
        ["TypeMismatch", "TypeMismatch", "TypeMismatch"],
        "{:?}",
        report(s)
    );
    assert!(codes("my $xs :T([Num])=[1]; my @a=(1,2); my $n :T(Int)=@a;").is_empty());
}
#[test]
fn records() {
    let s = "sub f :T({port?: Int} -> Int) ($c) { $c->{port} // 80 } f({}); f({port=>'bad'});";
    assert_eq!(codes(s), ["TypeMismatch"], "{:?}", report(s));
}
#[test]
fn packages() {
    let mut w = Workspace::default();
    w.insert("a.pl", "use Lib qw(f); f('bad'); Lib::f(3);".into());
    w.insert(
        "Lib.pm",
        "package Lib; sub f :T(Int -> Int) ($x){$x}".into(),
    );
    let r = w.analyze();
    assert_eq!(r["a.pl"].issues.len(), 1, "{r:?}");
    assert_eq!(r["a.pl"].symbols[0].def.file, "Lib.pm");
}
#[test]
fn shadow() {
    let r = report("my $x=4; if (1){my $x='hi';} my $y=$x;");
    assert!(r.symbols.iter().any(|s| s.name == "$y" && s.ty == Ty::Int));
}
#[test]
fn effects() {
    let s = "sub a :T(-> Void ![]) () {say 'test'} sub b :T(-> Void ![IO]) () {say 'test'}";
    assert_eq!(codes(s), ["EffectMismatch"], "{:?}", report(s));
}
#[test]
fn nominal() {
    let s = "use Kataron; newtype UserId = Int; sub get :T(UserId -> Int) ($id){1} get(3);get(UserId(4));";
    assert_eq!(codes(s), ["TypeMismatch"], "{:?}", report(s));
}
#[test]
fn data() {
    let s = include_str!("../example/result.pl");
    assert!(codes(s).is_empty(), "{:?}", report(s));
    assert_eq!(
        codes(&s.replace("Missing => sub { \"no user\" },", "")),
        ["NonExhaustive"]
    );
}
#[test]
fn callbacks() {
    let s = "sub apply :T((Int -> Str), Int -> Str) ($f,$x){ $f->($x) } apply(sub ($n) { 'text' }, 3); apply(sub ($n) { $n }, 3);";
    assert_eq!(codes(s), ["TypeMismatch"], "{:?}", report(s));
}
#[test]
fn flow() {
    let s = "sub len :T(Str? -> Int) ($s) { if(defined $s) { return length($s) } else {return 0} }";
    assert!(codes(s).is_empty(), "{:?}", report(s));
    assert_eq!(
        codes("sub x :T(Int? -> Int) ($n) {return $n}"),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes("sub x :T(Int? -> Int) ($n) {if(defined $n) { $n=undef; return $n } return 3}"),
        ["TypeMismatch"]
    );
}
#[test]
fn invalid_signature() {
    for s in [
        "x",
        "T -> T",
        "Int ->",
        "Int -> Any garbage",
        "[Void] -> Str",
        "Int, -> Int",
    ] {
        assert_eq!(
            codes(&format!("sub f :T({s}) ($x){{ $x }}")),
            ["InvalidSignature"],
            "{s}"
        );
    }
}
#[test]
fn editing() {
    let mut d = kataron::Document::new("あ😀\r\nxyz".into());
    assert_eq!(d.offset(0, 3), Some(7));
    assert_eq!(d.offset(0, 2), None);
    assert_eq!(d.position(10), (1, 1));
    d.replace(3..7, "🐱\nX");
    assert_eq!(d.position(11), (2, 0));
}
#[test]
fn methods() {
    let s = "package Calc; sub twice :T(Any, Int -> Int) ($self,$n) { $n * 2 } Calc->twice('oops'); Calc->twice(3);";
    assert_eq!(codes(s), ["TypeMismatch"], "{:?}", report(s));
}
#[test]
fn void_is_not_a_value() {
    assert_eq!(
        codes("sub f :T(-> Void) () { say 1 } my $v=f();"),
        ["VoidUse"]
    );
}
#[test]
fn tracking_declared_effects() {
    assert_eq!(
        codes(
            "sub log_it :T(Str -> Void ![IO]) ($s) {say $s} sub f :T(-> Void ![]) () {log_it('hello')}"
        ),
        ["EffectMismatch"]
    );
    assert!(codes("sub f :T(Int? -> Int) ($x) {defined $x ? $x + 1 : 1}").is_empty());
}

#[test]
fn workspace_reuses_reports_until_exports_change() {
    let mut ws = Workspace::default();
    ws.insert("a", "package A; sub value () {1}".into());
    ws.insert("b", "my $v :T(Int)=A::value();".into());
    let mut snapshot = ws.snapshot();
    assert!(snapshot.reports["b"].issues.is_empty());
    ws.insert("a", "package A; sub value () {2}".into());
    assert!(snapshot.update(&ws, "a"));
    ws.insert("a", "package A; sub value () {'oops'}".into());
    assert!(!snapshot.update(&ws, "a"));
    assert_eq!(snapshot.reports["b"].issues[0].code, "TypeMismatch");
    ws.docs.remove("a");
    assert!(!snapshot.update(&ws, "a"));
    assert_eq!(snapshot.reports["b"].issues[0].code, "Unchecked");
}

#[test]
fn native_aggregates_and_dynamic_keys() {
    assert!(codes("my %table; $table{foo} = 1; my @xs; $xs[0] = 1;").is_empty());
    assert_eq!(
        codes("my $r = {x => 1}; my $k = 'x'; $r->{$k}; $r->{missing};"),
        ["Unchecked", "UnknownField"]
    );
}

#[test]
fn edits_recompute_inferred_effects() {
    let mut ws = Workspace::default();
    ws.insert("a", "sub log_it :T(-> Void) () {}".into());
    ws.insert("b", "sub pure :T(-> Void ![]) () { log_it() }".into());
    let mut snapshot = ws.snapshot();
    assert!(snapshot.reports["b"].issues.is_empty());
    ws.insert("a", "sub log_it :T(-> Void) () { say 'test' }".into());
    assert!(!snapshot.update(&ws, "a"));
    assert_eq!(snapshot.reports["b"].issues[0].code, "EffectMismatch");
    assert!(snapshot.reports["a"].issues.is_empty());
}

#[test]
fn storage_bounds_follow_declarations_through_shadowing_and_unknown_calls() {
    let src = r#"
        my $x :T(Num) = 1;
        if (1) { my $x :T(Str) = "text"; $x = 2 }
        external($x);
        my $after = $x;
        $x = 1.25;
    "#;
    let r = report(src);
    let diagnostics: Vec<_> = r.issues.iter().map(|i| i.code).collect();
    assert_eq!(diagnostics, ["TypeMismatch", "Unchecked"]);
    assert!(
        r.symbols
            .iter()
            .any(|s| s.name == "$after" && s.ty == Ty::Num)
    );
    assert_eq!(
        r.symbols
            .iter()
            .rev()
            .find(|s| s.name == "$x")
            .unwrap()
            .def
            .span
            .start,
        src.find("$x").unwrap()
    );
}

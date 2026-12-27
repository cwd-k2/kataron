use kataron::{Workspace, types::Ty};
fn report(s: &str) -> kataron::Report {
    let mut ws = Workspace::default();
    ws.insert("a", s.into());
    ws.analyze().remove("a").unwrap()
}
fn codes(s: &str) -> Vec<&'static str> {
    report(s).issues().iter().map(|x| x.code).collect()
}
#[test]
fn shared_operators() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/language/scalar-operators.json")).unwrap();
    for case in fixture["cases"].as_array().unwrap() {
        let mut s = String::new();
        for (k, v) in fixture["variables"].as_object().unwrap() {
            s.push_str(&format!(
                "my {k}: {} = {}; ",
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
            .expressions()
            .iter()
            .find(|(range, _)| *range == (start..end))
            .map(|(_, t)| t.to_string());
        assert_eq!(ty.as_deref(), case["type"].as_str(), "{s} {r:?}");
    }
}
#[test]
fn nullable_and_arity() {
    let s = r#"use Kataron; sub port($n: Int | Undef): Int{ $n // 80 } port(0); port(undef); port("no"); port();"#;
    assert_eq!(
        codes(s),
        ["TypeMismatch", "ArityMismatch"],
        "{:?}",
        report(s)
    );
    assert!(
        codes(
            r#"sub port($n: Int | Undef = undef): Int {return 80 unless defined $n; $n} port();"#
        )
        .is_empty()
    );
}
#[test]
fn explicit_and_implicit() {
    assert_eq!(
        codes("sub a(): Int {3 / 2} sub b(): Int {return 3 / 2}"),
        ["TypeMismatch", "TypeMismatch"]
    );
    assert_eq!(codes("sub c(): Int {return (1,2)}"), ["ResultCount"]);
}
#[test]
fn generic() {
    assert_eq!(
        codes("sub id<t: Type>($x: t): t{ $x } my $a: Str = id(4); my $b: Str=id('hello');"),
        ["TypeMismatch"]
    );
    assert_eq!(codes("sub bad<t: Type>($x: t): t{1}"), ["TypeMismatch"]);
}
#[test]
fn arrays() {
    let s =
        "my $x: ArrayRef<Int>=[1]; my $y: ArrayRef<Num>=$x; push @$x, 1.5; my $z: Int=$x->[42];";
    assert_eq!(
        codes(s),
        ["TypeMismatch", "TypeMismatch", "TypeMismatch"],
        "{:?}",
        report(s)
    );
    assert!(codes("my $xs: ArrayRef<Num>=[1]; my @a=(1,2); my $n: Int=@a;").is_empty());
}
#[test]
fn records() {
    let s = "sub f($c: +{ port?: Int }): Int { $c->{port} // 80 } f(+{}); f(+{port=>'bad'});";
    assert_eq!(codes(s), ["TypeMismatch"], "{:?}", report(s));
}
#[test]
fn packages() {
    let mut w = Workspace::default();
    w.insert("a.pl", "use Lib qw(f); f('bad'); Lib::f(3);".into());
    w.insert("Lib.pm", "package Lib; sub f($x: Int): Int{$x}".into());
    let r = w.analyze();
    assert_eq!(r["a.pl"].issues().len(), 1, "{r:?}");
    assert_eq!(r["a.pl"].symbols()[0].def.file, "Lib.pm");
}
#[test]
fn shadow() {
    let r = report("my $x=4; if (1){my $x='hi';} my $y=$x;");
    assert!(
        r.symbols()
            .iter()
            .any(|s| s.name == "$y" && s.ty == Ty::Int)
    );
}
#[test]
fn effects() {
    let s = "sub a[Pure](): Void {say 'test'} sub b[IO](): Void {say 'test'}";
    assert_eq!(codes(s), ["EffectMismatch"], "{:?}", report(s));
}
#[test]
fn nominal() {
    let s = "use Kataron; package UserId {
    def __PACKAGE__: Type { value: Int }
    sub unwrap($self): Int { $self->{value} }
}
sub UserId($v: Int): UserId { bless +{value => $v}, 'UserId' }
sub get($id: UserId): Int{1} get(3);get(UserId(4));";
    assert_eq!(codes(s), ["TypeMismatch"], "{:?}", report(s));
}
#[test]
fn class_match_requires_all_members() {
    let s = include_str!("../../example/result.pl");
    assert!(codes(s).is_empty(), "{:?}", report(s));
    let missing =
        format!("{s} sub incomplete($r: Lookup): Int {{ match($r, Found => sub ($obj) {{1}}) }}");
    assert_eq!(codes(&missing), ["NonExhaustive"]);
}
#[test]
fn callbacks() {
    let s = "sub apply($f: (Int) -> Str, $x: Int): Str{ $f->($x) } apply(sub ($n) { 'text' }, 3); apply(sub ($n) { $n }, 3);";
    assert_eq!(codes(s), ["TypeMismatch"], "{:?}", report(s));
}
#[test]
fn flow() {
    let s =
        "sub len($s: Str | Undef): Int { if(defined $s) { return length($s) } else {return 0} }";
    assert!(codes(s).is_empty(), "{:?}", report(s));
    assert_eq!(
        codes("sub x($n: Int | Undef): Int {return $n}"),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes("sub x($n: Int | Undef): Int {if(defined $n) { $n=undef; return $n } return 3}"),
        ["TypeMismatch"]
    );
}
#[test]
fn invalid_signature() {
    for s in [
        "Missing",
        "ArrayRef<Void>",
        "Void",
        "Int garbage",
        "HashRef<Int, Num>",
        "Int |",
    ] {
        assert_eq!(
            codes(&format!("sub f($x: {s}): Int {{ 1 }}")),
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
    let s = "package Calc; sub twice($self: Any, $n: Int): Int { $n * 2 } Calc->twice('oops'); Calc->twice(3);";
    assert_eq!(codes(s), ["TypeMismatch"], "{:?}", report(s));
}
#[test]
fn void_is_not_a_value() {
    assert_eq!(codes("sub f(): Void { say 1 } my $v=f();"), ["VoidUse"]);
}
#[test]
fn tracking_declared_effects() {
    assert_eq!(
        codes("sub log_it[IO]($s: Str): Void {say $s} sub f[Pure](): Void {log_it('hello')}"),
        ["EffectMismatch"]
    );
    assert!(codes("sub f($x: Int | Undef): Int {defined $x ? $x + 1 : 1}").is_empty());
}

#[test]
fn workspace_reuses_reports_until_exports_change() {
    let mut ws = Workspace::default();
    ws.insert("a", "package A; sub value () {1}".into());
    ws.insert("b", "my $v: Int=A::value();".into());
    let mut snapshot = ws.snapshot();
    assert!(snapshot.reports()["b"].issues().is_empty());
    ws.insert("a", "package A; sub value () {2}".into());
    assert!(snapshot.update(&ws, "a"));
    ws.insert("a", "package A; sub value () {'oops'}".into());
    assert!(!snapshot.update(&ws, "a"));
    assert_eq!(snapshot.reports()["b"].issues()[0].code, "TypeMismatch");
    ws.docs.remove("a");
    assert!(!snapshot.update(&ws, "a"));
    assert_eq!(snapshot.reports()["b"].issues()[0].code, "Unchecked");
}

#[test]
fn native_aggregates_and_dynamic_keys() {
    assert!(codes("my %table; $table{foo} = 1; my @xs; $xs[0] = 1;").is_empty());
    assert_eq!(
        codes("my $r = +{x => 1}; my $k = 'x'; $r->{$k}; $r->{missing};"),
        ["Unchecked", "UnknownField"]
    );
}

#[test]
fn edits_recompute_inferred_effects() {
    let mut ws = Workspace::default();
    ws.insert("a", "sub log_it(): Void {}".into());
    ws.insert("b", "sub pure[Pure](): Void { log_it() }".into());
    let mut snapshot = ws.snapshot();
    assert!(snapshot.reports()["b"].issues().is_empty());
    ws.insert("a", "sub log_it(): Void { say 'test' }".into());
    assert!(!snapshot.update(&ws, "a"));
    assert_eq!(snapshot.reports()["b"].issues()[0].code, "EffectMismatch");
    assert!(snapshot.reports()["a"].issues().is_empty());
}

#[test]
fn storage_bounds_follow_declarations_through_shadowing_and_unknown_calls() {
    let src = r#"
        my $x: Num = 1;
        if (1) { my $x: Str = "text"; $x = 2 }
        external($x);
        my $after = $x;
        $x = 1.25;
    "#;
    let r = report(src);
    let diagnostics: Vec<_> = r.issues().iter().map(|i| i.code).collect();
    assert_eq!(diagnostics, ["TypeMismatch", "Unchecked"]);
    assert!(
        r.symbols()
            .iter()
            .any(|s| s.name == "$after" && s.ty == Ty::Num)
    );
    assert_eq!(
        r.symbols()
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

#[test]
fn lexical_keywords_cannot_silently_replace_ordinary_calls() {
    let source = r#"
        use Kataron;
        sub decide($n: Int): Int { $n + 1 }
        sub match($n: Int): Int { $n + 1 }
        my $ok: Int = main::decide(1);
        {
            no Kataron;
            my $plain = decide(1);
            my $other = match(2);
        }
        my $bad = decide(1);
    "#;
    assert_eq!(codes(source), ["InvalidDecision"]);
    assert!(codes("sub decide { 1 } sub match {2} my $x=decide(3); my $y=match(4);").is_empty());
}

use super::{codes, example, inferred, report};
use kataron::{Workspace, types::Ty};

#[test]
fn published_programs() {
    for i in [0, 1, 2, 3, 4, 11] {
        let r = report(example(i));
        assert!(r.issues().is_empty(), "example {i}: {:?}", r.issues());
    }
    assert_eq!(inferred(&report(example(0)), "$numbers"), "ArrayRef<Int>");
    let r = report(example(1));
    for (name, ty) in [
        ("$word", "Str"),
        ("$number", "Int"),
        ("@rest", "Tuple<Str, Bool>"),
        ("$pair", "TupleRef<Int, Str>"),
        ("$second", "Str"),
    ] {
        assert_eq!(inferred(&r, name), ty)
    }
    assert_eq!(inferred(&report(example(2)), "$mail"), "Str | Undef");
}

#[test]
fn primitive_contexts() {
    assert_eq!(
        codes(
            "my $n: Int = 'x'; my $a: ArrayRef<Int> = [1, 'bad']; my %p: Hash<Num> = (x => 'no');"
        ),
        ["TypeMismatch"; 3]
    );
    assert_eq!(
        codes(
            "sub pair(){return (1, 'hi')} my $p=pair(); my ($n: Str, $s, $missing: Int) = pair();"
        ),
        ["ResultCount", "TypeMismatch", "TypeMismatch"]
    );
    assert_eq!(
        codes("sub greet[Pure]($name: Str = 'world'): Str {$name} greet(); greet(undef);"),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes(
            "sub f[Pure]($n: Int): Str {return $n} my $fn = sub[Pure]($x: Int): Int{ say $x; $x }; $fn->('bad');"
        ),
        ["TypeMismatch", "EffectMismatch", "TypeMismatch"]
    );
    assert_eq!(
        codes("sub apply<T: Type>[Pure]($x: T): T {1}"),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes("my $x: ArrayRef<NoType> = []; sub f($n: Bad): Str { 'text' }"),
        ["InvalidType", "InvalidSignature"]
    );
}

#[test]
fn guard_and_cross_file_inference() {
    let mut w = Workspace::default();
    w.insert("A.pm","package A; use Exporter 'import'; our @EXPORT=qw(make); sub make ($b){return undef unless $b; +{id=>1}} sub add {my ($x,$y)=@_;$x+$y}".into());
    w.insert("app.pl","use A; my $u=make(1); if (defined $u) { A::add($u->{id}, 'bad'); $u->{typo} } unknown(); my $n=1+'x';".into());
    let reports = w.analyze();
    let r = &reports["app.pl"];
    assert_eq!(
        r.issues().iter().map(|i| i.code).collect::<Vec<_>>(),
        ["TypeMismatch", "UnknownField", "Unchecked", "TypeMismatch"],
        "{:?}",
        r.issues()
    );
    assert_eq!(inferred(r, "$u"), "+{ id: Int } | Undef");
    assert_eq!(inferred(&reports["A.pm"], "add"), "[Pure](Num, Num) -> Num");
    assert_eq!(codes("use A (); make(1);"), ["Unchecked"]);
}

#[test]
fn words_in_perl_are_inert() {
    let s = r#"my $q = q{
def Phantom: Type = Int;
sub bogus[Pure]($x: Int): Int { $x }
};
my $other = <<'DOC';
def Trick: Type = Str;
DOC
=pod
def Pod: Type = Str;
=cut
my $n: Phantom=2; my $m: Trick=2; my $k: Pod=3;
"#;
    assert_eq!(codes(s), ["InvalidType"; 3]);
}

#[test]
fn evidence_and_constraints() {
    let s = "def IsSerializable: Type -> Prop = axiom();
    impl IsSerializable<Int> = axiom();
    where<T: Type> (IsSerializable<T>) {
        impl IsSerializable<ArrayRef<T>> = axiom();
    }
    sub show<T: Type>[Pure]($x: T): Str where IsSerializable<T> { 'ok' }
    show([1]); show(['x']);";
    let r = report(s);
    assert_eq!(codes(s), ["Unproven"], "{:?}", r.issues());
    assert_eq!(&s[r.issues()[0].span.clone()], "show(['x'])");
    assert_eq!(
        codes(
            "def Port: Type = Int { 1 <= $_ && $_ <= 65535 }; my $ok: Port=443; my $bad: Port=70000;"
        ),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes("def bad: IsSubtype<Str, Num> = auto_prove();"),
        ["Unproven"]
    );
}

#[test]
fn effect_variables_and_untyped_callers() {
    let s="sub apply<A: Type, B: Type, E: Effect>[E]($x: A, $f: [E](A) -> B): B where IsSubset<E, IO> { $f->($x) }
        sub noisy[IO]($x: Int): Int {say $x; $x}
        sub run(){apply(1, \\&noisy)}
        sub bad[Pure](): Int {run()}";
    let r = report(s);
    assert_eq!(codes(s), ["EffectMismatch"], "{:?}", r.issues());
    assert_eq!(inferred(&r, "run"), "[IO]() -> Int");
    let mut ws = Workspace::default();
    ws.insert("a", s.replace("bad[Pure]", "bad[IO]"));
    let mut snap = ws.snapshot();
    assert!(snap.reports()["a"].issues().is_empty());
    ws.insert("a", s.replace("[IO]", "[Network]"));
    snap.update(&ws, "a");
    assert_eq!(snap.reports()["a"].issues(), ws.analyze()["a"].issues());
    assert!(
        snap.reports()["a"]
            .issues()
            .iter()
            .any(|d| d.code == "Unproven")
    )
}

#[test]
fn lexical_rows_and_alias_locations() {
    let s =
        "def Box<T: Type>: Type = +{value: T}; my $x: Box<Int> = +{value=>1}; my $y=$x->{value};";
    let r = report(s);
    assert_eq!(r.at(s.find("Box<Int>").unwrap()).unwrap().def.span, 4..7);
    assert!(
        r.symbols()
            .iter()
            .any(|s| s.name == "$y" && s.ty == Ty::Int)
    );
    let code = format!(
        "{}\nmy $renamed=rename_user(+{{ name=>'A', id=>42 }}, 'B'); my $v=$renamed->{{id}};",
        example(2)
    );
    let r = report(&code);
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    assert_eq!(inferred(&r, "$v"), "Int");
}

#[test]
fn static_terms_validation_and_effects() {
    let families = concat!(
        include_str!("../../fixtures/packages/option.pl"),
        include_str!("../../fixtures/packages/result.pl")
    );
    for i in [5, 6, 7, 8, 9, 10, 12, 13] {
        // The reference explicitly reuses definitions between fragments.
        let prefix = match i {
            8..=10 => families,
            13 => "def IsPositive($n: Int): Prop = $n > 0;",
            _ => "",
        };
        let text = format!("{prefix}\n{}", example(i));
        let r = report(&text);
        assert!(r.issues().is_empty(), "example {i}: {:?}", r.issues())
    }
    let check = |i: usize, tail: &str| codes(&format!("{}\n{tail}", example(i)));
    assert_eq!(
        check(
            6,
            r"sub remote[Network](): Int { 1 } inspect(\&remote); inspect(sub {42});"
        ),
        ["Unproven"]
    );
    assert_eq!(
        check(7, "clamp(5,4,2);clamp(5,2,4);divide(1,0);"),
        ["Unproven", "TypeMismatch"]
    );
    assert_eq!(
        codes("def bad<P: Prop>: (P) -> P = def ($x) { die 'never' };"),
        ["InvalidType"]
    );
    assert_eq!(
        codes(
            "def P: Type = +{display: [Pure](Int) -> Str}; impl P = +{display=>sub[Pure]($x: Int): Int{$x}};"
        ),
        ["InvalidType"]
    );
    assert_eq!(codes(example(14)), ["Unchecked", "Unchecked"]);
}

#[test]
fn unknowns_and_polymorphic_projections() {
    let r=report("sub id ($x) { $x } sub row {my ($n)=@_; +{n=>$n}} sub add {my $a=shift; my $b=shift; $a+$b}
        my $n=row(4)->{n}; my $s=row('hi')->{n}; my $x=id(1); my $y=id('x'); add('bad', 2);");
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    for (name, ty) in [("$n", "Int"), ("$s", "Str"), ("$x", "Int"), ("$y", "Str")] {
        assert_eq!(inferred(&r, name), ty)
    }
    let s = "sub f[Pure]($r: +{n?: Int}): Int {return 0 unless defined $r->{n}; $r->{n}}";
    assert!(codes(s).is_empty(), "{:?}", report(s).issues());
    assert_eq!(codes("sub bad[Pure]() { say 1 }"), ["EffectMismatch"]);
}

#[test]
fn changing_a_premise_invalidates_proof_replay() {
    let src = "def higher: IsSubtype<Int, Num> = auto_prove(); sub only<T: Type>[Pure]($v: T): T where IsSubtype<T, Num> { $v } my $i=only(1);";
    let mut ws = Workspace::default();
    ws.insert("a", src.into());
    let r = ws.analyze().remove("a").unwrap();
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    let cert = kataron::Certificates::from([("a".into(), r.into_evidence())]);
    assert!(ws.verify_sources(&cert).unwrap()["a"].issues().is_empty());
    ws.insert("a", src.replace("only(1)", "only('x')"));
    assert!(
        ws.verify_sources(&cert).unwrap()["a"]
            .issues()
            .iter()
            .any(|d| d.code == "InvalidProof")
    );
}

#[test]
fn edits_remove_inferred_requirements_and_default_exports() {
    let mut ws = Workspace::default();
    let lib =
        "package A; use Exporter 'import'; our @EXPORT=qw(convert); sub convert($n){ $n + 1 }";
    ws.insert("A.pm", lib.into());
    ws.insert("script.pl", "use A; convert('sample');".into());
    let mut snapshot = ws.snapshot();
    assert_eq!(
        snapshot.reports()["script.pl"].issues()[0].code,
        "TypeMismatch"
    );
    let edited = lib.replace("$n + 1", "$n . '!'");
    ws.insert("A.pm", edited.clone());
    snapshot.update(&ws, "A.pm");
    assert!(snapshot.reports()["script.pl"].issues().is_empty());
    for code in [
        edited.replace("use Exporter 'import';", " # Exporter\n"),
        edited.clone(),
    ] {
        ws.insert("A.pm", code);
        snapshot.update(&ws, "A.pm");
        assert_eq!(snapshot.reports(), &ws.analyze());
    }
    ws.insert("A.pm", edited.replace("@EXPORT", "@EXPORT_OK"));
    snapshot.update(&ws, "A.pm");
    assert_eq!(
        snapshot.reports()["script.pl"].issues()[0].code,
        "Unchecked"
    );
}

#[test]
fn storage_and_reference_contexts() {
    assert!(
        codes("my @a: Array<Int> = (); my %h: Hash<Int> = (); my @n: Array<Num> = (1,2);")
            .is_empty()
    );
    assert_eq!(
        codes("my $t: TupleRef<Int, Str> = [1, 's']; push @$t, 0;"),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes("my @a: Array<Int> = (); push @a, 'x';"),
        ["TypeMismatch"]
    );
}

#[test]
fn unchanged_shop_and_typed_boundary() {
    let mut w = Workspace::default();
    let root = std::path::Path::new("tests/fixtures/standalone")
        .canonicalize()
        .unwrap();
    kataron_project::load(&mut w, &root).unwrap();
    assert_eq!(w.docs.len(), 3);
    let app = root.join("t/shop.t").to_string_lossy().into_owned();
    let price = root
        .join("lib/Local/Price.pm")
        .to_string_lossy()
        .into_owned();
    let mut snapshot = w.snapshot();
    assert!(snapshot.reports().values().all(|r| r.issues().is_empty()));
    let original = w.docs[&app].text.clone();
    w.insert(
        &app,
        original
            .replace("->{stock}", "->{missing}")
            .replace("total(120", "total('oops'"),
    );
    snapshot.update(&w, &app);
    let r = &snapshot.reports()[&app];
    assert_eq!(
        r.issues()
            .iter()
            .filter(|i| i.code != "Unchecked")
            .map(|i| i.code)
            .collect::<Vec<_>>(),
        ["TypeMismatch", "UnknownField"]
    );
    w.insert(&app, original);
    w.insert(
        &price,
        "package Local::Price; sub total[Pure]($price: Int, $count: Int): Int { $price * $count }"
            .into(),
    );
    snapshot.update(&w, &price);
    assert_eq!(inferred(&snapshot.reports()[&app], "$total"), "Int");
    assert!(snapshot.reports().values().all(|r| r.issues().is_empty()));
    assert_eq!(
        snapshot.reports()[&app].symbols(),
        w.analyze()[&app].symbols()
    );
}

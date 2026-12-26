use kataron::{Report, Workspace, types::Ty};
fn report(s: &str) -> Report {
    let mut ws = Workspace::default();
    ws.insert("app.pl", s.into());
    ws.analyze().remove("app.pl").unwrap()
}
fn codes(s: &str) -> Vec<&'static str> {
    report(s).issues().iter().map(|d| d.code).collect()
}
fn inferred(r: &Report, key: &str) -> String {
    r.symbols()
        .iter()
        .rfind(|s| s.declaration && s.name == key)
        .unwrap()
        .notation()
}
fn example(i: usize) -> &'static str {
    include_str!("../docs/reference/syntax.md")
        .split("```kataron\n")
        .nth(i + 1)
        .unwrap()
        .split("```")
        .next()
        .unwrap()
}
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
        include_str!("fixtures/packages/option.pl"),
        include_str!("fixtures/packages/result.pl")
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
        codes("def bad<P: Prop>: (P) -> P = sub ($x) { die 'never' };"),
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

const TYPES: &str = r#"package Local::Types;
use Exporter 'import';
our @EXPORT = qw(Id);
our @EXPORT_OK = qw(User Box read_user);
def Id: Type = Int;
def User: Type = +{ id: Id };
def Box<T: Type>: Type = +{ value: T };
def Hidden: Type = Str;
sub read_user[Pure]($id: Id): User { +{ id => $id } }
1;"#;

#[test]
fn type_exports_are_resolved_before_consumers() {
    let mut ws = Workspace::default();
    let app =
        "use Local::Types qw(User Box read_user); my $row: Box<User> = +{value=>read_user(1)};";
    ws.insert("app.pl", app.into());
    ws.insert("default.pl", "use Local::Types; my $x: Id = 1;".into());
    ws.insert(
        "qualified.pl",
        "use Local::Types (); my $x: Local::Types::Id = 1;".into(),
    );
    ws.insert("Types.pm", TYPES.into());
    ws.insert(
        "Bridge.pm",
        "package Bridge; use Local::Types qw(User); our @EXPORT_OK = qw(User); 1;".into(),
    );
    ws.insert(
        "via.pl",
        "use Bridge qw(User); my $u: User = +{ id=>42 };".into(),
    );
    let mut snap = ws.snapshot();
    for (path, r) in snap.reports() {
        assert!(r.issues().is_empty(), "{path}: {:?}", r.issues());
    }
    let main = &snap.reports()["app.pl"];
    assert_eq!(inferred(main, "$row"), "+{ value: +{ id: Int } }");
    for (pos, _) in app.match_indices("User") {
        assert_eq!(main.at(pos).unwrap().def.file, "Types.pm");
    }
    ws.insert("Types.pm", TYPES.replace("Type = Int", "Type = Str"));
    snap.update(&ws, "Types.pm");
    for path in ["app.pl", "default.pl", "qualified.pl", "via.pl"] {
        assert_eq!(
            snap.reports()[path].issues()[0].code,
            "TypeMismatch",
            "{path}"
        );
        assert_eq!(snap.reports()[path].issues(), ws.analyze()[path].issues());
    }
    ws.insert("Types.pm", TYPES.replace("qw(User Box", "qw(Box"));
    snap.update(&ws, "Types.pm");
    assert!(
        snap.reports()["app.pl"]
            .issues()
            .iter()
            .any(|d| d.code == "InvalidType")
    );
}

#[test]
fn type_visibility_and_collisions() {
    let mut ws = Workspace::default();
    ws.insert("Types.pm", TYPES.into());
    ws.insert(
        "Other.pm",
        "package Other; our @EXPORT=qw(Id); def Id: Type = Str; 1;".into(),
    );
    for (source, code) in [
        ("use Local::Types (); my $i: Id = 1;", "InvalidType"),
        ("use Local::Types; my $u: User = +{ id=>1 };", "InvalidType"),
        ("use Local::Types qw(Hidden);", "InvalidType"),
        (
            "use Local::Types (); my $x: Local::Types::Hidden = 'x';",
            "InvalidType",
        ),
        ("use Local::Types; use Other;", "DuplicateDefinition"),
    ] {
        ws.insert("app.pl", source.into());
        let r = ws.analyze();
        assert!(
            r["app.pl"].issues().iter().any(|d| d.code == code),
            "{source}: {:?}",
            r["app.pl"].issues()
        );
    }
}

#[test]
fn unverified_writes_keep_the_bound_but_do_not_prove_it() {
    let r = report(
        "my $n: Int = external(); my $a: Int = $n; $n = 42; my $b = $n; $n = other(); my $c = $n; $n = 'wrong';",
    );
    for name in ["$n", "$a", "$c"] {
        assert_eq!(inferred(&r, name), "Unchecked");
    }
    assert_eq!(inferred(&r, "$b"), "Int");
    assert_eq!(
        r.issues().iter().filter(|d| d.code == "Unchecked").count(),
        5
    );
    assert_eq!(r.issues().last().unwrap().code, "TypeMismatch");
    assert_eq!(
        codes("sub narrow[Pure]($x: Any): Int { $x }"),
        ["TypeMismatch"]
    );
}

#[test]
fn partial_signatures_keep_inferred_slots() {
    let r = report(
        "sub add($x: Int, $y) { $x + $y } add(1,'bad');
        sub pick[Pure]($x: Int, $y) { $y } my $a=pick(1,2); my $b=pick(1,'ok');
        sub as_int($x): Int { $x } as_int('oops');",
    );
    assert_eq!(inferred(&r, "add"), "[Pure](Int, Num) -> Num");
    assert_eq!(inferred(&r, "$a"), "Int");
    assert_eq!(inferred(&r, "$b"), "Str");
    assert_eq!(inferred(&r, "as_int"), "[Pure](Int) -> Int");
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["TypeMismatch"; 2],
        "{:?}",
        r.issues()
    );
}

#[test]
fn imported_types_in_rules_and_nominal_constructors() {
    let mut w = Workspace::default();
    w.insert(
        "Types.pm",
        concat!(
            "package Types; our @EXPORT_OK=qw(Id Option Some None); def Id: Type = Int; ",
            include_str!("fixtures/packages/option.pl"),
            " 1;"
        )
        .into(),
    );
    w.insert(
        "check.pl",
        "use Types qw(Id Option Some None);
        impl CanPrint<Id> = axiom();
        sub show<T: Type>[Pure]($x: T): Str where CanPrint<T> { 'ok' }
        my $v: Option<Id> = Some(1); my $empty: Types::Option<Id> = None();
        show(42); show('bad');"
            .into(),
    );
    let r = w.analyze();
    let issues = &r["check.pl"].issues();
    assert_eq!(
        issues.iter().map(|d| d.code).collect::<Vec<_>>(),
        ["Unproven"],
        "{issues:?}"
    );
    assert_eq!(
        &w.docs["check.pl"].text[issues[0].span.clone()],
        "show('bad')"
    );
}

#[test]
fn destructuring_separates_bounds_from_unchecked_values() {
    let r = report(
        "my ($n,$s): Tuple<Int, Str> = (external(),'ok'); $n='wrong'; $s=42;
        my ($x: Int, $y) = (external(),42); $x='wrong';",
    );
    for name in ["$n", "$x"] {
        assert_eq!(inferred(&r, name), "Unchecked");
    }
    assert_eq!(inferred(&r, "$s"), "Str");
    assert_eq!(inferred(&r, "$y"), "Int");
    assert_eq!(
        r.issues()
            .iter()
            .filter(|d| d.code == "TypeMismatch")
            .count(),
        3,
        "{:?}",
        r.issues()
    );
}

#[test]
fn omitted_effects_propagate_through_bodies_callbacks_and_recursion() {
    let src = r#"sub even($x: Int): Bool { $x ? odd($x-1) : true }
    sub odd($x: Int): Bool { $x ? even($x-1) : false }
    sub emit($x: Int): Int { say $x; $x }
    sub log_rec($n: Int): Int { $n ? log_rec($n-1) : emit(0) }
    sub relay<E: Effect>($f: [E]() -> Int): Int { $f->() }
    my $plain = sub ($n: Int): Int { $n * 2 };
    my $logged = sub (): Int { relay(sub { log_rec(2) }) };
    "#;
    let r = report(src);
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for name in ["even", "odd", "$plain"] {
        assert!(inferred(&r, name).contains("[Pure]"), "{name}");
    }
    for name in ["emit", "log_rec", "$logged"] {
        assert!(inferred(&r, name).contains("[IO]"), "{name}");
    }
    assert!(inferred(&r, "relay").contains("[E]"));
    assert!(
        codes(&format!("{src} sub deny[Pure](): Int {{ log_rec(2) }}")).contains(&"EffectMismatch")
    );
}
#[test]
fn pure_requires_a_body_or_an_explicit_promise() {
    for declaration in [
        "sub target(): Int;",
        "sub target[AnyEffect](): Int { 1 }",
        "sub target(): Int { external() }",
    ] {
        let r = report(&format!(
            "{declaration} sub wrapper(): Int {{ target() }} sub strict[Pure](): Int {{ wrapper() }}"
        ));
        assert!(!inferred(&r, "wrapper").contains("[Pure]"));
        assert!(
            r.issues().iter().any(|d| d.code == "Unproven"),
            "{declaration}"
        );
    }
    assert!(codes("sub target[Pure](): Int; sub checked[Pure](): Int { target() }").is_empty());
}

#[test]
fn recursive_effects_can_shrink_after_an_editor_change() {
    let mut w = Workspace::default();
    let source = "sub count($n: Int): Int { return count($n-1) if $n; say 1; 0 }";
    w.insert("lib.pl", source.into());
    w.insert("app.pl", "sub run[Pure](): Int { count(4) }".into());
    let mut snapshot = w.snapshot();
    assert_eq!(
        snapshot.reports()["app.pl"].issues()[0].code,
        "EffectMismatch"
    );
    w.insert("lib.pl", source.replace("say 1;", ""));
    snapshot.update(&w, "lib.pl");
    assert_eq!(
        inferred(&snapshot.reports()["lib.pl"], "count"),
        "[Pure](Int) -> Int"
    );
    assert!(snapshot.reports()["app.pl"].issues().is_empty());
}

#[test]
fn implicit_argument_tails_and_list_producers() {
    let r = report(
        r#"
        sub config { my ($self, %opts) = @_; $self->{tag} = 1; delete $self->{old}; $self->{name} = $opts{name}; }
        sub unpacked { my $class = shift; my ($k,$value) = @_; $value->{id} }
        sub direct { my %args = @_; $args{flag} }
        my ($key, $row) = external(); my $id = $row->{id};
        my ($one, $missing) = (1);
        my $count = (my @list = (1,2)); my $matches = grep { $_ } @list;
    "#,
    );
    for (name, expected) in [
        ("%opts", "Hash<Unchecked>"),
        ("%args", "Hash<Unchecked>"),
        ("$value", "Unchecked"),
        ("$row", "Unchecked"),
        ("$missing", "Undef"),
        ("$count", "Int"),
        ("$matches", "Int"),
    ] {
        assert_eq!(inferred(&r, name), expected, "{name}");
    }
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].message, "unresolved call to external");
}

#[test]
fn aggregate_writes_respect_sigils_and_declared_shapes() {
    let r = report(
        r#"
        my $item=42; my %item: Hash<Int> = (); my @item: Array<Int> = (1);
        $item{$row->{key}} = 'bad'; $item[0] = 'bad'; delete $item{unused};
        my $same = $item; my $field = $item{foo};
        my $r = {a => 1}; my $alias = $r; $alias->{b} = "new"; my $b = $r->{b};
        my $closed: +{a: Int} = +{a=>1}; $closed->{b} = 1;
        my $typo = $r->{missing};
    "#,
    );
    assert_eq!(inferred(&r, "$same"), "Int");
    assert_eq!(inferred(&r, "$field"), "Int | Undef");
    assert_eq!(inferred(&r, "$b"), "Str");
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        [
            "TypeMismatch",
            "TypeMismatch",
            "UnknownField",
            "UnknownField"
        ],
        "{:?}",
        r.issues()
    );
}

#[test]
fn implicit_callbacks_own_their_arguments() {
    let r = report(
        r#"
        my $cb = sub { my ($x) = @_; 42 }; my $answer = $cb->(1,2);
        my $apply: (Int) -> Int = sub { my $n = shift; $n };
        my $bad: (Str) -> Int = sub { my $s = shift; $s };
        my $fixed = sub ($v: Int): Int { $v }; $fixed->(1,2);
    "#,
    );
    assert_eq!(inferred(&r, "$answer"), "Int");
    assert_eq!(inferred(&r, "$n"), "Int");
    assert_eq!(inferred(&r, "$s"), "Str");
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["TypeMismatch", "ArityMismatch"],
        "{:?}",
        r.issues()
    );
}

#[test]
fn bare_constants_and_custom_imports_remain_distinct_from_literals() {
    let mut w = Workspace::default();
    w.insert(
        "Dynamic.pm",
        "package Dynamic; our @EXPORT_OK=qw(one); sub import { }".into(),
    );
    w.insert(
        "app.pl",
        r#"use Dynamic qw(-types); sub VALUE(){42}
        my $known = VALUE + 3; my $unknown = OTHER + 1; my $bad = 'literal' + 1;"#
            .into(),
    );
    let r = &w.analyze()["app.pl"];
    assert_eq!(inferred(r, "$known"), "Int");
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["Unchecked", "Unchecked", "TypeMismatch"],
        "{:?}",
        r.issues()
    );
}

#[test]
fn duplicate_bodies_and_growing_recursion_do_not_poison_other_files() {
    let mut w = Workspace::default();
    w.insert("a.pm", "package A; sub own { 1 }".into());
    w.insert("b.pm", "package A; sub own { 'two' }".into());
    w.insert(
        "c.pm",
        "package C; sub nested { [nested()] } sub count { 1 }".into(),
    );
    let mut s = w.snapshot();
    assert!(
        s.reports()["b.pm"]
            .issues()
            .iter()
            .any(|d| d.code == "DuplicateDefinition")
    );
    assert!(
        s.reports()["c.pm"]
            .issues()
            .iter()
            .any(|d| d.code == "Unchecked")
    );
    assert_eq!(inferred(&s.reports()["c.pm"], "count"), "[Pure]() -> Int");
    assert!(s.reports().values().all(|r| {
        r.issues()
            .iter()
            .all(|d| d.message != "inference did not converge")
    }));
    w.insert(
        "c.pm",
        "package C; sub nested { 42 } sub count { 1 }".into(),
    );
    s.update(&w, "c.pm");
    assert_eq!(s.reports()["c.pm"].symbols(), w.analyze()["c.pm"].symbols());
    assert!(s.reports()["c.pm"].issues().is_empty());
}

#[test]
fn joined_arrays_are_indexed_in_each_branch() {
    let r = report(
        "my @items=(1); if ($flag) { push @items, 's' } my $first=$items[0]; my $last=$items[-1]; my $maybe=$items[1];",
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    assert_eq!(inferred(&r, "$first"), "Int");
    assert_eq!(inferred(&r, "$last"), "Int | Str");
    assert_eq!(inferred(&r, "$maybe"), "Str | Undef");
}

#[test]
fn perl_context_and_destructive_lists() {
    let r = report(
        r#"
        my %a=(x=>1,y=>'str');
        my ($i,$s)=@a{qw(x y)};
        my $r={x=>1,y=>'str'};
        my ($x,$y)=@{$r}{qw(x y)};
        my @v=(1,'str');
        my $one=shift @v; my $two=pop @v; my $empty=pop @v;
        my $count=keys %a; my @k=keys %a;
        my $parts=split /-/, 'a-b'; my @words=split /-/, 'a-b';
        my ($sec,$min)=gmtime(100); my $date=localtime(100);
        my %out; @out{qw(left right)}=(1,'two');
        my $amount=(@v=(1,2));
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for name in [
        "$i", "$x", "$one", "$count", "$parts", "$sec", "$min", "$amount",
    ] {
        assert_eq!(inferred(&r, name), "Int", "{name}");
    }
    for name in ["$s", "$y", "$two", "$date"] {
        assert_eq!(inferred(&r, name), "Str");
    }
    for name in ["@k", "@words"] {
        assert_eq!(inferred(&r, name), "Array<Str>");
    }
    assert_eq!(inferred(&r, "$empty"), "Undef");
}

#[test]
fn inferred_storage_and_explicit_bounds() {
    let r = report(
        r#"
        my $f; $f->{a}{x}=1; $f->{a}{y}='ok';
        my $seen=$f->{a}{x}; my $other=$f->{a}{y};
        my @list=(); $list[0]=1; $list[1]='ok'; my $last=$list[-1];
        my $ref=[]; my $alias=$ref; $alias->[0]=7; my $after=$ref;
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    assert_eq!(inferred(&r, "$seen"), "Int");
    assert_eq!(inferred(&r, "$other"), "Str");
    assert_eq!(inferred(&r, "$last"), "Str");
    assert_eq!(inferred(&r, "$after"), "ArrayRef<Int>");
    for s in [
        "my $p: TupleRef<Int, Str> = [1,'x']; pop @$p;",
        "my $p: ArrayRef<Int> = [1]; my $alias=$p; $alias->[0]='x';",
        "my %a: Hash<Int> = (x=>1); @a{qw(x)}=('bad');",
        "my $p: +{nested: +{n: Int}} = {nested=>{n=>1}}; $p->{nested}{n}='bad';",
        "my $p: Undef = undef; $p->{key}=1;",
        "my @x=(1,2); my $v=$x['bad'];",
    ] {
        assert!(codes(s).contains(&"TypeMismatch"), "{s} {:?}", codes(s));
    }
}

#[test]
fn loop_and_guard_facts_expire() {
    let r = report(
        r#"
        my $n=4; my @a=(0,) x $n; my $last=$n-1;
        for my $i(0..$last) {my $safe=$a[$i]; $i=100; my $unsafe=$a[$i];}
        my $flag=shift; my $opt; $opt=3 if $flag;
        if ($flag) {my $val=$opt;}
        $flag=1;
        if ($flag) {my $maybe=$opt;}
        my $found; for my $v(1..4){$found=1; last;}
        my $after=$found;
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for name in ["$safe", "$val"] {
        assert_eq!(inferred(&r, name), "Int");
    }
    for name in ["$unsafe", "$maybe", "$after"] {
        assert_eq!(inferred(&r, name), "Int | Undef", "{name}");
    }
}

#[test]
fn numeric_guards_are_lexical_and_dont_change_string_contracts() {
    let r = report(
        r#"
        use Scalar::Util qw(looks_like_number);
        my $input='42';
        if(looks_like_number($input)){my $sum=$input+1;my $text=$input;}
        my $b=sprintf('%d',42); my $ok=$b+1;
        my $raw='bad';my $bad=$raw+1;
    "#,
    );
    assert_eq!(inferred(&r, "$text"), "Str");
    assert_eq!(inferred(&r, "$b"), "Str");
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["TypeMismatch"],
        "{:?}",
        r.issues()
    );
    assert!(
        codes("my $x='bad'; if(Scalar::Util::looks_like_number($x)){ $x='bad'; my $y=$x+1;}")
            .contains(&"TypeMismatch")
    );
    assert!(codes("my $bad: Int=Scalar::Util::refaddr(undef);").contains(&"TypeMismatch"));
    assert!(codes("sub looks_like_number($s: Str): Int {1} my $x='abc'; if(looks_like_number($x)){my $n=$x+1;}").contains(&"TypeMismatch"));
}

#[test]
fn captures_keep_text_and_match_failure() {
    let r = report(
        r#"
        my ($len) = '15' =~ /^([0-9]+)$/;
        my ($first,$last)='1-7' =~ /^(\d+)-(\d*)$/;
        my $total=$len+$last-$first;
        my $ref={};my $address=Scalar::Util::refaddr($ref);
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for name in ["$len", "$first", "$last"] {
        assert_eq!(inferred(&r, name), "Str | Undef");
    }
    assert_eq!(inferred(&r, "$total"), "Num");
    assert_eq!(inferred(&r, "$address"), "Int");
    for s in [
        r#"my ($n)='42'=~/(\d+)/; my $x: Int=$n;"#,
        r#"my ($n)='42'=~/(\d+)/; $n='oops'; my $x=$n+1;"#,
        "my $s='no'; my $x=Scalar::Util::refaddr($s)==Scalar::Util::refaddr($s);",
    ] {
        assert!(codes(s).contains(&"TypeMismatch"), "{s}");
    }
}

#[test]
fn initializers_and_wantarray_have_separate_contexts() {
    let r = report(
        r#"
        my $v; BEGIN { if($^O eq 'x'){$v=1}else{$v=2} }
        my $a=$v;
        sub choose {return 42 unless wantarray; ('left', 'right');}
        my $n=choose(); my ($left,$right)=choose();
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for name in ["$n", "$a"] {
        assert_eq!(inferred(&r, name), "Int");
    }
    for name in ["$left", "$right"] {
        assert_eq!(inferred(&r, name), "Str");
    }
}

#[test]
fn equality_does_not_force_object_parameters_to_numbers() {
    let r = report(
        r#"
        sub check_identity {
            my ($self,$other)=@_;
            my $id=$self->{id};
            return $self==$other;
        }
        my $item={position=>undef,weight=>0};
        $item->{position}=5; $item->{weight}=1.5;
        my $position=$item->{position}; my $score=$item->{weight};
        my $same=$item==$item;
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    assert_eq!(inferred(&r, "$position"), "Int");
    assert_eq!(inferred(&r, "$score"), "Num");
    assert_eq!(inferred(&r, "$same"), "Bool");
    assert!(codes("my $a: +{n:Int} = {n=>0}; $a->{n}=1.5;").contains(&"TypeMismatch"));
    assert!(codes("my $r = {}; my $n = $r + 1;").contains(&"TypeMismatch"));
}

#[test]
fn forward_declarations_and_explicit_replacements_are_not_duplicate_bodies() {
    for source in [
        "sub run; sub run { 3 } my $n=run();",
        "sub run { 'old' } BEGIN { undef &run; } sub run { 3 } my $n=run();",
    ] {
        let r = report(source);
        assert!(r.issues().is_empty(), "{:?}", r.issues());
        assert_eq!(inferred(&r, "$n"), "Int");
    }
    for source in [
        "sub run; sub run {1} sub run {2}",
        "sub run {1} BEGIN { undef &other; } sub run {2}",
        "sub run {1} BEGIN { undef &run; } sub run {2} sub run {3}",
    ] {
        assert!(codes(source).contains(&"DuplicateDefinition"), "{source}")
    }
}

#[test]
fn package_scope_and_imported_block_calls_preserve_following_declarations() {
    for header in ["", "use Kataron; sub value($x: Int): Int { $x }"] {
        let r = report(&format!(
            "package Top; {header} {{ package Nested; }} sub tail {{ 5 }} my $x=Top::tail();"
        ));
        assert_eq!(inferred(&r, "$x"), "Int", "{:?}", r.issues());
    }
    let r = report("use Try::Tiny; try { 1 } or warn 'bad'; sub following { 1 }");
    assert!(
        r.issues().iter().all(|d| d.code == "Unchecked"),
        "{:?}",
        r.issues()
    );
    assert!(inferred(&r, "following").ends_with(" -> Int"));
    assert!(!codes("use Try::Tiny; try { 1 } or ;").is_empty());
}

#[test]
fn scalar_and_list_consumers_project_each_return_path() {
    let r = report(
        r#"
        sub items { my @xs=(1,2); return @xs; }
        my $n=items(); my ($a,$b)=items();
        sub absent {return ()}
        my $empty=absent();
        my @clock=Time::HiRes::gettimeofday();
        my $micros=$clock[1];
        my $seconds=Time::HiRes::gettimeofday();
        my $count=map { $_=>1 } qw(a b);
        my $bad=$count->{a};
    "#,
    );
    for key in ["$n", "$a", "$b", "$micros", "$count"] {
        assert_eq!(inferred(&r, key), "Int", "{key} {:?}", r.issues());
    }
    assert_eq!(inferred(&r, "$empty"), "Undef");
    assert_eq!(inferred(&r, "$seconds"), "Num");
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["TypeMismatch"],
        "{:?}",
        r.issues()
    );
}

#[test]
fn index_evidence_expires_on_resize_and_does_not_cover_conditional_pushes() {
    let r = report(
        r#"
        my @keys=@_; my @lens;
        for (@keys){push @lens,length($_);}
        for my $i (0..$#keys){my $inside=$lens[$i];}
        my $outside=$lens[8];
        push @keys,'extra';
        for my $j (0..$#keys){my $changed=$lens[$j];}
        my @some;
        for (@keys){push @some,length($_) if $_;}
        for my $k (0..$#keys){my $partial=$some[$k];}
    "#,
    );
    assert_eq!(inferred(&r, "$inside"), "Int", "{:?}", r.issues());
    for name in ["$outside", "$changed", "$partial"] {
        assert!(
            inferred(&r, name).contains("Undef"),
            "{name}: {}",
            inferred(&r, name)
        );
    }
}

#[test]
fn split_can_only_use_a_matching_live_capture() {
    for (pre, pat, defined) in [
        ("", r"/(\t)/", true),
        ("", r"/\t/", false),
        ("", r"/(,)/", false),
        ("$s='';", r"/(\t)/", false),
    ] {
        let r = report(&format!(
            r#"sub measure {{
            my $s=shift; return 0 if $s !~ /\t/; {pre}
            my $last;
            for my $part (split({pat},$s)) {{ $last=length $part; }}
            my $result=$last;
        }}"#
        ));
        assert_eq!(
            inferred(&r, "$result"),
            if defined { "Int" } else { "Int | Undef" },
            "{pre} {pat}"
        );
    }
}

#[test]
fn universal_can_keeps_a_known_method_signature_and_local_overrides() {
    let r = report(
        r#"
        package Field;
        sub read_value($self: Str,$index: Int): Str {"ok"}
        my $reader=Field->can('read_value');
        if($reader){my $value=$reader->('Field',2); my $bad=$reader->('Field','no');}
        package Override;
        sub can($self: Str,$name: Str): Int {1}
        my $own=Override->can('x');
    "#,
    );
    assert!(inferred(&r, "$reader").contains("Undef"));
    assert_eq!(inferred(&r, "$value"), "Str", "{:?}", r.issues());
    assert_eq!(inferred(&r, "$own"), "Int");
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["TypeMismatch"],
        "{:?}",
        r.issues()
    );
}

#[test]
fn lexical_guards_do_not_launder_bad_operands_or_declared_storage() {
    for source in [
        r"my $n='-oops'; $n =~ s/^\-//; my $bad=$n+1;",
        r"my ($a,$b)=split /e/, 'nope'; $a =~ s/^\-//; my $bad=$a+1;",
        r"my $x: +{width: Int} = +{width=>1}; $x->{width} ||= 'wide';",
        r"my @a: Array<Int> = (2,3); push @a, (shift ? 'oops' : 4);",
        r"my $s: Str='no'; my $v=$s+2;",
    ] {
        assert!(
            codes(source).contains(&"TypeMismatch"),
            "{source}: {:?}",
            codes(source)
        );
    }
    assert!(
        codes("my $h=+{}; my $ok=!$h->{x} || $h->{x}==0; my $bad=$h->{oops};")
            .contains(&"UnknownField")
    );
}

#[test]
fn defined_index_and_file_test_facts_require_a_live_guard() {
    let r = report(
        r#"
        my @a: Array<Int> = (1, 2); my $i=shift;
        if(defined $a[$i]){
            my $value=$a[$i];
            $i=9;
            my $changed=$a[$i];
        }
        if(-r _){ my @st=stat(_); my $atime=$st[8]; }
        my @maybe=stat(_); my $stime=$maybe[8];
    "#,
    );
    for key in ["$value", "$atime"] {
        assert_eq!(inferred(&r, key), "Int", "{key} {:?}", r.issues());
    }
    for key in ["$changed", "$stime"] {
        assert_eq!(inferred(&r, key), "Int | Undef", "{key} {:?}", r.issues());
    }
}

#[test]
fn try_callback_returns_do_not_constrain_the_enclosing_function() {
    let r = report(
        r#"use Try::Tiny;
        sub run(): Int { try { return 'text' } or warn 'no'; return 2; }
    "#,
    );
    assert!(
        r.issues().iter().all(|d| d.code == "Unchecked"),
        "{:?}",
        r.issues()
    );
    assert!(inferred(&r, "run").ends_with(" -> Int"));
}

#[test]
fn imported_handler_modifiers_preserve_both_callback_scopes() {
    for condition in ["if", "unless"] {
        let source = format!(
            r#"use Try::Tiny;
            sub run($flag: Int): Int {{
                try {{ my $t: Int='bad1'; return 'text' }}
                catch {{ my $u: Int='bad2'; return 'caught' }} {condition} $flag;
                return 2;
            }}
            sub following {{ 1 }}
        "#
        );
        let r = report(&source);
        assert!(
            !r.issues().iter().any(|i| i.code == "Syntax"),
            "{:?}",
            r.issues()
        );
        assert_eq!(
            r.issues()
                .iter()
                .filter(|i| i.code == "TypeMismatch")
                .count(),
            2,
            "{:?}",
            r.issues()
        );
        assert!(inferred(&r, "run").ends_with(" -> Int"));
        assert!(inferred(&r, "following").ends_with(" -> Int"));
    }
    for prelude in [
        "use v5.16; use Try::Tiny;",
        "use Try::Tiny qw(try catch);",
        "use v5.40; no feature 'try'; use Try::Tiny;",
    ] {
        assert!(
            !codes(&format!(
                "{prelude} try {{ 1 }} catch {{ 2 }} unless $flag;"
            ))
            .contains(&"Syntax"),
            "{prelude}"
        );
    }
    for bad in [
        "try { 1 } catch { 2 } unless $flag;",
        "use Try::Tiny (); try { 1 } catch { 2 } unless $flag;",
        "use Try::Tiny qw(try); try { 1 } catch { 2 } unless $flag;",
        "use v5.40; use Try::Tiny; try { 1 } catch { 2 } unless $flag;",
        "use Try::Tiny; use feature 'try'; try { 1 } catch { 2 } unless $flag;",
        "use Try::Tiny; try { 1 } catch { 2 } unless ;",
        "use Try::Tiny; try { 1 } catch { my $a=; } unless $flag;",
    ] {
        assert!(codes(bad).contains(&"Syntax"), "{bad}");
    }
}

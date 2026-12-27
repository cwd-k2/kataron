use kataron::{Workspace, signature, types::Names};

#[test]
fn shared_type_grammar_and_printing() {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/language/types.json")).unwrap();
    let names = Names::new();
    for (category, entries) in data.as_object().unwrap() {
        let valid = !category.starts_with("bad");
        for s in entries.as_array().unwrap() {
            let s = s.as_str().unwrap();
            let result = signature::value(s, &names);
            assert_eq!(result.is_ok(), valid, "{s}: {result:?}");
            if let Ok(t) = result {
                assert_eq!(signature::value(&t.to_string(), &names).unwrap(), t, "{s}");
            }
        }
    }
}
fn codes(s: &str) -> Vec<&'static str> {
    let mut w = Workspace::default();
    w.insert("types.pl", s.into());
    w.analyze()["types.pl"]
        .issues()
        .iter()
        .map(|i| i.code)
        .collect()
}
#[test]
fn context_flows_into_fresh_literals_but_does_not_widen_aliases() {
    assert!(codes(include_str!("../../example/types.pl")).is_empty());
    assert!(
        codes("sub make(): ArrayRef<+{ id: Num, name?: Str }> { return [+{id=>1}] }").is_empty()
    );
    assert_eq!(
        codes("my $a: ArrayRef<+{ id: Int }> = [+{id=>1},+{}];"),
        ["MissingField"]
    );
    assert_eq!(
        codes("my $a: HashRef<ArrayRef<Int>>=+{x=>['oops']};"),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes("my $a: ArrayRef<Int>=[1]; my $b: HashRef<ArrayRef<Num>>=+{x=>$a};"),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes("my $a: +{ id: Int | Undef, meta?: Str }=+{};"),
        ["MissingField"]
    );
    assert!(codes("my $a: +{ id: Int | Undef, meta?: Str }=+{id=>undef};").is_empty());
    assert_eq!(
        codes("my $a: +{ id: Int | Undef, meta?: Str }=+{id=>1, meta=>undef};"),
        ["TypeMismatch"]
    );
}
#[test]
fn generic_callbacks_keep_outer_variables_rigid() {
    let source = "sub apply<a: Type, b: Type>($x: a, $f: (a) -> b): b { $f->($x) }";
    assert!(
        codes(&format!(
            "{source} my $s: Str=apply(1, sub ($n) {{ 'ok' }});"
        ))
        .is_empty()
    );
    assert_eq!(
        codes(&format!("{source} my $s: Str=apply(1, sub ($n) {{ $n }});")),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes(&source.replace("$f->($x)", "$f->(1)")),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes("my $f: (Int) -> Str = sub ($x) { $x };"),
        ["TypeMismatch"]
    );
}
#[test]
fn scalar_contracts_require_scalar_storage() {
    assert_eq!(codes("my @a: ArrayRef<Int>=(1,2);"), ["InvalidType"]);
}
#[test]
fn type_names_and_annotation_boundaries() {
    assert_eq!(codes("my $a: Int: Str = 1;"), ["InvalidType"]);
    assert_eq!(codes("use Kataron; def Int: Type = Str;"), ["InvalidType"]);
    assert_eq!(
        codes("use Kataron; def Id: Type = Int; def Id: Type = Str;"),
        ["InvalidType"]
    );
    assert_eq!(
        codes("sub type($n: Int): Int{$n} type('wrong');"),
        ["TypeMismatch"]
    );
}

#[test]
fn parameters_have_lexical_scope_and_are_fresh_per_call() {
    assert!(
        codes(
            "sub copy<value: Type>($x: value): value { my $y: value = $x; $y }
        my $a: Int=copy(1); my $b: Str=copy('x');"
        )
        .is_empty()
    );
    assert_eq!(
        codes("sub f<a: Type>($x: a): a { my $y: b=$x; $x }"),
        ["InvalidType"]
    );
    assert_eq!(
        codes("sub f<a: Type>($x: a): a { $x } my $z: a=1;"),
        ["InvalidType"]
    );
    assert_eq!(
        codes("use Kataron; def proof1: Printable<a> = auto_prove();"),
        ["InvalidType"]
    );
    assert_eq!(
        codes("sub external<a: Type>($x0: a): a; my $n: Int=external('x');"),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes("sub external<a: Type>($x0: a): a; external();"),
        ["ArityMismatch"]
    );
}

#[test]
fn type_applications_are_checked_in_declarations_calls_and_proofs() {
    assert!(codes(include_str!("../../example/generics.pl")).is_empty());
    let prefix = "use Kataron; def Pair<a: Type, b: Type>: Type = +{ first: a, second: b };
        def Flip<x: Type, y: Type>: Type = Pair<y, x>;
        def proof2: IsSubtype<Flip<Int, Str>, Pair<Str, Int>> = auto_prove();";
    assert!(codes(prefix).is_empty());
    for ty in [
        "Pair",
        "Pair<>",
        "Pair<Int>",
        "Pair<Int, Int, Int>",
        "Pair<a, Int>",
    ] {
        assert_eq!(
            codes(&format!("{prefix} my $p: {ty};")),
            ["InvalidType"],
            "{ty}"
        );
    }
    for head in [
        "Bad<a: Type, a: Type>",
        "Bad<A>",
        "Bad<1: Type>",
        "Bad<X: Missing>",
    ] {
        assert_eq!(
            codes(&format!("use Kataron; def {head}: Type = Int;")),
            ["InvalidType"],
            "{head}"
        );
    }
    assert_eq!(
        codes("use Kataron; def Bad<a: Type>: Type = b;"),
        ["InvalidType"]
    );
    assert_eq!(
        codes(&format!(
            "{prefix} my $x: Flip<Int, Str>=+{{first=>1, second=>'oops'}};"
        )),
        ["TypeMismatch"; 2]
    );
}

#[test]
fn type_parameters_specialize_each_package_in_a_union() {
    let family = concat!(
        "use Kataron; ",
        include_str!("../fixtures/packages/result.pl")
    );
    for expr in ["Ok(1)", "Err('x')"] {
        assert!(codes(&format!("{family} my $r: Result<Int, Str>={expr};")).is_empty());
    }
    for expr in ["Ok('bad')", "Err(1)"] {
        assert_eq!(
            codes(&format!("{family} my $r: Result<Int, Str>={expr};")),
            ["TypeMismatch"]
        );
    }
    let f = "sub unwrap($r: Result<Int, Str>): Int { match($r, Ok => sub ($x) {$x->value}, Err => sub ($e) {$e->value}) }";
    assert_eq!(codes(&format!("{family} {f}")), ["TypeMismatch"]);
    assert_eq!(
        codes(&format!(
            "{family} sub partial($r: Result<Int, Str>): Int {{ match($r, Ok=>sub ($x){{$x->value}}); }}"
        )),
        ["NonExhaustive"]
    );
}

#[test]
fn aliases_are_scoped_and_expansion_is_bounded() {
    let mut w = Workspace::default();
    w.insert(
        "Types.pm",
        "package Types; use Kataron; our @EXPORT_OK = qw(Box); def Box<a: Type>: Type = +{ item: a };".into(),
    );
    w.insert(
        "app.pl",
        "use Types qw(Box); my $x: Box<Int>=+{item=>1};".into(),
    );
    let mut snapshot = w.snapshot();
    assert!(snapshot.reports()["app.pl"].issues().is_empty());
    w.insert(
        "Types.pm",
        "package Types; use Kataron; our @EXPORT_OK = qw(Box); def Box<a: Type>: Type = +{ item: ArrayRef<a> };"
            .into(),
    );
    assert!(!snapshot.update(&w, "Types.pm"));
    assert_eq!(
        snapshot.reports()["app.pl"].issues()[0].code,
        "TypeMismatch"
    );
    let nested = format!("{}Int{}", "Dup<".repeat(16), ">".repeat(16));
    assert_eq!(
        codes(&format!(
            "use Kataron; def Dup<a: Type>: Type = +{{ x: a, y: a }}; my $x: {nested};"
        )),
        ["InvalidType"]
    );
}

#[test]
fn branches_specialize_complementary_slots_before_matching() {
    let s = concat!(
        "use Kataron; ",
        include_str!("../fixtures/packages/result.pl"),
        "
        sub select_value($flag: Bool): Int {
            my $v = $flag ? Ok(42) : Err('missing');
            match($v, Ok => sub ($n){$n->value}, Err => sub ($s){0})
        }"
    );
    assert_eq!(codes(s), Vec::<&str>::new());
}

#[test]
fn explicit_closure_contracts_check_the_definition_and_the_caller() {
    assert!(codes(include_str!("../../example/magic.pl")).is_empty());
    let code = |s: &str| codes(&format!("use Kataron; {s}"));
    assert!(code("my $f = sub ($x: Int): Int { $x + 1 }; my $n: Int = $f->(3);").is_empty());
    assert_eq!(
        code("my $f = sub ($x: Int): Int { 'bad' };"),
        ["TypeMismatch"]
    );
    assert_eq!(
        code("my $f = sub ($x: Int): Int { $x }; $f->('s');"),
        ["TypeMismatch"]
    );
    assert_eq!(
        code("my $f = sub (): Int { 42 }; $f->(1);"),
        ["ArityMismatch"]
    );
    assert_eq!(
        code("my $f = sub[Pure]($x: Int): Int { say $x; $x };"),
        ["EffectMismatch"]
    );
    assert_eq!(
        code("my $f = sub ($x: Bogus): Int { 4 };"),
        ["InvalidSignature"]
    );
}

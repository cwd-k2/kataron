use kataron::{Workspace, signature, types::Names};

#[test]
fn shared_type_grammar_and_printing() {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../t/fixtures/types.json")).unwrap();
    let names = Names::new();
    for (category, entries) in data.as_object().unwrap() {
        let valid = !category.starts_with("bad");
        for s in entries.as_array().unwrap() {
            let s = s.as_str().unwrap();
            if category.ends_with("values") {
                let result = signature::value(s, &names);
                assert_eq!(result.is_ok(), valid, "{s}: {result:?}");
                if let Ok(t) = result {
                    assert_eq!(signature::value(&t.to_string(), &names).unwrap(), t, "{s}");
                }
            } else {
                let result = signature::signature(s, &names);
                assert_eq!(result.is_ok(), valid, "{s}: {result:?}");
                if let Ok(t) = result {
                    assert_eq!(
                        signature::signature(&t.to_string(), &names).unwrap(),
                        t,
                        "{s}"
                    );
                }
            }
        }
    }
}
fn codes(s: &str) -> Vec<&'static str> {
    let mut w = Workspace::default();
    w.insert("types.pl", s.into());
    w.analyze()["types.pl"]
        .issues
        .iter()
        .map(|i| i.code)
        .collect()
}
#[test]
fn context_flows_into_fresh_literals_but_does_not_widen_aliases() {
    assert!(codes(include_str!("../example/types.pl")).is_empty());
    assert!(codes("sub make :T(-> [{id: Num, name?: Str}]) () { return [{id=>1}] }").is_empty());
    assert_eq!(
        codes("my $a :T([{id: Int}]) = [{id=>1},{}];"),
        ["MissingField"]
    );
    assert_eq!(codes("my $a :T({[Int]})={x=>['oops']};"), ["TypeMismatch"]);
    assert_eq!(
        codes("my $a :T([Int])=[1]; my $b :T({[Num]})={x=>$a};"),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes("my $a :T({id: Int?, meta?: Str})={};"),
        ["MissingField"]
    );
    assert!(codes("my $a :T({id: Int?, meta?: Str})={id=>undef};").is_empty());
    assert_eq!(
        codes("my $a :T({id: Int?, meta?: Str})={id=>1, meta=>undef};"),
        ["TypeMismatch"]
    );
}
#[test]
fn generic_callbacks_keep_outer_variables_rigid() {
    let source = "sub apply :T(a, (a -> b) -> b) ($x,$f) { $f->($x) }";
    assert!(
        codes(&format!(
            "{source} my $s :T(Str)=apply(1, sub ($n) {{ 'ok' }});"
        ))
        .is_empty()
    );
    assert_eq!(
        codes(&format!(
            "{source} my $s :T(Str)=apply(1, sub ($n) {{ $n }});"
        )),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes(&source.replace("$f->($x)", "$f->(1)")),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes("my $f :T((Int -> Str)) = sub ($x) { $x };"),
        ["TypeMismatch"]
    );
}
#[test]
fn scalar_contracts_require_scalar_storage() {
    assert_eq!(codes("my @a :T([Int])=(1,2);"), ["InvalidType"]);
}
#[test]
fn type_names_and_annotation_boundaries() {
    assert_eq!(codes("my $a :T(Int) :T(Str) = 1;"), ["InvalidType"]);
    assert_eq!(codes("use Kataron; data Int = Item(Str);"), ["InvalidType"]);
    assert_eq!(
        codes("use Kataron; type Id = Int; data Id = Item(Str);"),
        ["InvalidType"]
    );
    assert_eq!(
        codes("sub type :T(Int -> Int) ($n){$n} type('wrong');"),
        ["TypeMismatch"]
    );
}

#[test]
fn parameters_have_lexical_scope_and_are_fresh_per_call() {
    assert!(
        codes(
            "sub copy :T(value -> value) ($x) { my $y :T(value) = $x; $y }
        my $a :T(Int)=copy(1); my $b :T(Str)=copy('x');"
        )
        .is_empty()
    );
    assert_eq!(
        codes("sub f :T(a -> a) ($x) { my $y :T(b)=$x; $x }"),
        ["InvalidType"]
    );
    assert_eq!(
        codes("sub f :T(a -> a) ($x) { $x } my $z :T(a)=1;"),
        ["InvalidType"]
    );
    assert_eq!(codes("use Kataron; prove Printable(a);"), ["InvalidClaim"]);
    assert_eq!(
        codes("sub external :T(a -> a); my $n :T(Int)=external('x');"),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes("sub external :T(a -> a); external();"),
        ["ArityMismatch"]
    );
}

#[test]
fn type_applications_are_checked_in_declarations_calls_and_proofs() {
    assert!(codes(include_str!("../example/generics.pl")).is_empty());
    let prefix = "use Kataron; type Pair(a, b) = {first: a, second: b};
        type Flip(x, y) = Pair(y, x);
        prove Flip(Int, Str) <: Pair(Str, Int);";
    assert!(codes(prefix).is_empty());
    for ty in [
        "Pair",
        "Pair()",
        "Pair(Int)",
        "Pair(Int, Int, Int)",
        "Pair(a, Int)",
    ] {
        assert_eq!(
            codes(&format!("{prefix} my $p :T({ty});")),
            ["InvalidType"],
            "{ty}"
        );
    }
    for head in ["Bad(a, a)", "Bad(A)", "Bad()", "Bad(where)"] {
        assert_eq!(
            codes(&format!("use Kataron; type {head} = Int;")),
            ["InvalidType"],
            "{head}"
        );
    }
    assert_eq!(codes("use Kataron; type Bad(a) = b;"), ["InvalidType"]);
    assert_eq!(
        codes(&format!(
            "{prefix} my $x :T(Flip(Int, Str))={{first=>1, second=>'oops'}};"
        )),
        ["TypeMismatch"; 2]
    );
}

#[test]
fn tagged_parameters_belong_to_the_family_and_specialize_each_arm() {
    let family = "use Kataron; data Result(a, e) = Ok(a) | Err(e);";
    for expr in ["Ok(1)", "Err('x')"] {
        assert!(codes(&format!("{family} my $r :T(Result(Int, Str))={expr};")).is_empty());
    }
    for expr in ["Ok('bad')", "Err(1)"] {
        assert_eq!(
            codes(&format!("{family} my $r :T(Result(Int, Str))={expr};")),
            ["TypeMismatch"]
        );
    }
    let f = "sub unwrap :T(Result(Int, Str) -> Int) ($r) { match($r, Ok => sub ($x) {$x}, Err => sub ($e) {$e}) }";
    assert_eq!(codes(&format!("{family} {f}")), ["TypeMismatch"]);
    assert_eq!(
        codes(&format!(
            "{family} my $r :T(Result(Int, Str))=Ok(1); match($r, Ok=>sub ($x){{$x}});"
        )),
        ["NonExhaustive"]
    );
}

#[test]
fn aliases_are_scoped_and_expansion_is_bounded() {
    let mut w = Workspace::default();
    w.insert(
        "Types.pm",
        "package Types; use Kataron::Library; type Box(a) = {item: a};".into(),
    );
    w.insert(
        "app.pl",
        "use Types qw(Box); my $x :T(Box(Int))={item=>1};".into(),
    );
    let mut snapshot = w.snapshot();
    assert!(snapshot.reports["app.pl"].issues.is_empty());
    w.insert(
        "Types.pm",
        "package Types; use Kataron::Library; type Box(a) = {item: [a]};".into(),
    );
    assert!(!snapshot.update(&w, "Types.pm"));
    assert_eq!(snapshot.reports["app.pl"].issues[0].code, "TypeMismatch");
    let nested = format!("{}Int{}", "Dup(".repeat(16), ")".repeat(16));
    assert_eq!(
        codes(&format!(
            "use Kataron; type Dup(a) = {{x: a, y: a}}; my $x :T({nested});"
        )),
        ["InvalidType"]
    );
}

#[test]
fn branches_specialize_complementary_slots_before_matching() {
    let s = "use Kataron; data Result(a, e) = Ok(a) | Err(e);
        sub select_value :T(Bool -> Int) ($flag) {
            my $v = $flag ? Ok(42) : Err('missing');
            match($v, Ok => sub ($n){$n}, Err => sub ($s){0})
        }";
    assert_eq!(codes(s), Vec::<&str>::new());
}

#[test]
fn explicit_closure_contracts_check_the_definition_and_the_caller() {
    assert!(codes(include_str!("../example/magic.pl")).is_empty());
    let code = |s: &str| codes(&format!("use Kataron -runtime; {s}"));
    assert!(
        code("my $f = sub :T(Int -> Int) ($x) { $x + 1 }; my $n :T(Int) = $f->(3);").is_empty()
    );
    assert_eq!(
        code("my $f = sub :T(Int -> Int) ($x) { 'bad' };"),
        ["TypeMismatch"]
    );
    assert_eq!(
        code("my $f = sub :T(Int -> Int) ($x) { $x }; $f->('s');"),
        ["TypeMismatch"]
    );
    assert_eq!(
        code("my $f = sub :T(Int -> Int) () { 42 };"),
        ["SignatureArity"]
    );
    assert_eq!(
        code("my $f = sub :T(Int -> Int ![]) ($x) { say $x; $x };"),
        ["EffectMismatch"]
    );
    assert_eq!(
        code("my $f = sub :T(Bogus -> Int) ($x) { 4 };"),
        ["InvalidSignature"]
    );
}

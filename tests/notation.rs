use typist::{Workspace, signature, types::Bindings};

#[test]
fn shared_type_grammar_and_printing() {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../t/fixtures/types.json")).unwrap();
    let names = Bindings::new();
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
    let source = "sub apply :T(<A, B> A, (A -> B) -> B) ($x,$f) { $f->($x) }";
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
fn reject_obsolete_and_misplaced_annotations() {
    assert_eq!(codes("my $a :Sig(Int)=1;"), ["InvalidType"]);
    assert_eq!(
        codes("sub f :Sig(Int -> Int) ($x) { $x }"),
        ["InvalidSignature"]
    );
    assert_eq!(codes("my @a :T([Int])=(1,2);"), ["InvalidType"]);
}
#[test]
fn type_names_and_annotation_boundaries() {
    assert_eq!(codes("my $a :T(Int) :T(Str) = 1;"), ["InvalidType"]);
    assert_eq!(
        codes("BEGIN { data Int => Item => 'Str'; }"),
        ["InvalidType"]
    );
    assert_eq!(
        codes("BEGIN { type Id => 'Int'; data Id => Item => 'Str'; }"),
        ["InvalidType"]
    );
    assert_eq!(
        codes("sub type :T(Int -> Int) ($n){$n} type('wrong');"),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes("CHECK { type Id => 'Int' } my $n :T(Id) = 0;"),
        ["InvalidType"]
    );
}

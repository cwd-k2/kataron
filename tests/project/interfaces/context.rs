use super::inferred;
use kataron::Workspace;

#[test]
fn contextual_results_specialize_per_use_and_check_both_implementation_arms() {
    let mut w = Workspace::default();
    w.insert(
        "Inventory.pt",
        r#"
package Inventory;
our @EXPORT_OK=qw(find tokens);
sub find[IO](): Context<Int, Tuple<Str, Int>>;
sub tokens<a: Type>[Pure]($v:a): Context<a, Array<a>>;
"#
        .into(),
    );
    w.insert(
        "app.pl",
        r#"
use Inventory qw(find tokens);
my $n=find();
my ($sku,$count)=find();
my $word=tokens("red");
my @ids=tokens(1);
sub take($a:Str,$b:Int): Int { return $b }
my $ok=take(find());
sub discarded {find(); 1}
sub wrap { return find() }
my @w=wrap();
"#
        .into(),
    );
    let good = r#"package Inventory;
sub find { wantarray ? ("sku",42) : 1 }
sub tokens { my ($v)=@_; return $v unless wantarray; return ($v,$v); }
"#;
    let mut s = w.snapshot();
    for (text, error) in [
        (good.to_string(), None),
        (good.replace(": 1", ": 'oops'"), Some("scalar return")),
        (good.replace("42", "'oops'"), Some("list return")),
        (good.replace("($v,$v)", "($v,'oops')"), Some("list element")),
        (good.to_string(), None),
    ] {
        w.insert("Inventory.pm", text);
        s.update(&w, "Inventory.pm");
        assert_eq!(s.reports(), &w.analyze());
        let reports = s.reports();
        let issues = reports["Inventory.pm"].issues();
        if let Some(context) = error {
            assert!(
                issues
                    .iter()
                    .any(|i| i.code == "TypeMismatch" && i.message.contains(context)),
                "{issues:?}"
            );
        } else {
            assert!(issues.is_empty(), "{issues:?}");
        }
        let app = &reports["app.pl"];
        assert!(app.issues().is_empty(), "{:?}", app.issues());
        for (name, ty) in [
            ("$n", "Int"),
            ("$sku", "Str"),
            ("$count", "Int"),
            ("$word", "Str"),
            ("@ids", "Array<Int>"),
            ("$ok", "Int"),
            ("discarded", "[IO]() -> Int"),
            ("@w", "Tuple<Str, Int>"),
        ] {
            inferred(app, name, ty);
        }
    }
}

#[test]
fn contextual_conventions_do_not_become_storage_or_runtime_contracts() {
    for result in [
        "Context<Tuple<Int,Str>, Array<Str>>",
        "Context<Int, ArrayRef<Int>>",
        "Context<Void, Tuple<Str>>",
        "Context<Int>",
        "Context<Int, Array<Str>> | Undef",
    ] {
        let mut w = Workspace::default();
        w.insert("Local.pt", format!("package Local; sub f(): {result};"));
        assert!(
            w.analyze()["Local.pt"]
                .issues()
                .iter()
                .any(|d| d.code == "InvalidSignature"),
            "{result}"
        );
    }
    for (path, code) in [
        (
            "Local.pt",
            "package Local; sub f($x:Context<Str, Tuple<Int>>): Int;",
        ),
        ("app.pl", "sub f(): Context<Str, Tuple<Int>> {1}"),
    ] {
        let mut w = Workspace::default();
        w.insert(path, code.into());
        assert!(
            w.analyze()[path]
                .issues()
                .iter()
                .any(|d| d.code == "InvalidSignature")
        );
    }
}

#[test]
fn flattened_arguments_retain_element_contracts_and_possible_arity() {
    let mut w = Workspace::default();
    w.insert(
        "Source.pt",
        "package Source; sub values<a: Type>($v:a): Context<a, Array<a>>;".into(),
    );
    w.insert(
        "app.pl",
        r#"
sub strings(@items: Str) { my $first=$items[0]; 1 }
sub pair($x:Str,$y:Str): Int { 1 }
strings(Source::values('ok'));
strings(Source::values(42));
strings('ok', 'fine', 3);
pair(Source::values('ok'));
"#
        .into(),
    );
    let reports = w.analyze();
    let app = &reports["app.pl"];
    inferred(app, "$first", "Str | Undef");
    assert_eq!(
        app.issues().iter().map(|i| i.code).collect::<Vec<_>>(),
        ["TypeMismatch", "TypeMismatch", "Unchecked"],
        "{:?}",
        app.issues()
    );
    assert!(app.issues()[1].message.contains("argument 3"));
    assert!(app.issues()[2].message.contains("list expansion"));
}

#[test]
fn list_results_distinguish_an_array_reference_from_its_contents() {
    for (expr, accepts_ref) in [
        ("wantarray ? [42] : 0", true),
        ("return 0 unless wantarray; [42]", true),
        ("if (wantarray) { return [42] } else { return 0 }", true),
        ("my @items=(42); wantarray ? @items : 0", false),
        (
            "my @items=(42); return 0 unless wantarray; return @items",
            false,
        ),
    ] {
        for (list, expected) in [
            ("Tuple<ArrayRef<Int>>", accepts_ref),
            ("Array<Int>", !accepts_ref),
        ] {
            let mut w = Workspace::default();
            w.insert(
                "Local.pt",
                format!("package Local; sub fetch(): Context<Int, {list}>;"),
            );
            w.insert("Local.pm", format!("package Local; sub fetch {{ {expr} }}"));
            let reports = w.analyze();
            let issues = reports["Local.pm"].issues();
            if expected {
                assert!(issues.is_empty(), "{expr} {list} {issues:?}");
            } else {
                assert!(
                    issues.iter().any(|d| d.code == "TypeMismatch"),
                    "{expr} {list} {issues:?}"
                );
            }
        }
    }
}

#[test]
fn an_unknown_spread_keeps_obligations_on_the_fixed_prefix() {
    let mut w = Workspace::default();
    w.insert(
        "app.pl",
        r#"
sub pair($x:Str, $y:Int): Int { 1 }
sub notify { my ($sink, $msg) = @_; $sink->send($msg) }
pair(42, split /,/, $ENV{DATA});
pair(split(/,/, $ENV{DATA}), 42);
notify("not an object", split /,/, $ENV{DATA});
notify(split /,/, $ENV{DATA});
"#
        .into(),
    );
    let reports = w.analyze();
    let issues = reports["app.pl"].issues();
    // The last 42 can be in either slot. Only the first 42 is certainly wrong.
    assert_eq!(
        issues.iter().filter(|i| i.code == "TypeMismatch").count(),
        1,
        "{issues:?}"
    );
    assert!(
        issues
            .iter()
            .any(|i| i.message.contains("argument 1 of pair")),
        "{issues:?}"
    );
    assert_eq!(
        issues
            .iter()
            .filter(|i| i.message.contains("supports send/1"))
            .count(),
        1,
        "{issues:?}"
    );
    assert_eq!(
        issues
            .iter()
            .filter(|i| i.message.contains("list expansion"))
            .count(),
        4,
        "{issues:?}"
    );
}

#[test]
fn a_dynamic_line_must_pass_a_nominal_guard_before_entering_a_typed_list() {
    let mut w = Workspace::default();
    w.insert(
        "Item.pt",
        "package Item; def __PACKAGE__: Type; sub store(@entries: __PACKAGE__): Int;".into(),
    );
    for (expr, valid) in [
        ("$_ isa Item ? $_ : die 'bad'", true),
        ("$_ isa Item ? $_ : ()", true),
        ("$_ isa Item ? $_ : 'wrong'", false),
        ("$_ isa $dynamic ? $_ : die 'bad'", false),
        ("$_ isa Item ? 'wrong' : $_", false),
        ("$_", false),
    ] {
        w.insert(
            "client.pl",
            format!(
                "sub save {{ my ($entries,$dynamic)=@_; Item::store(map {{ {expr} }} @$entries) }}"
            ),
        );
        let all = w.analyze();
        let r = &all["client.pl"];
        assert_eq!(r.issues().is_empty(), valid, "{expr}: {:?}", r.issues());
    }
}

#[test]
fn returned_callbacks_and_tuples_check_literal_values_in_context() {
    let mut w = Workspace::default();
    w.insert("F.pt","package F; sub row[Pure]($n: Int): TupleRef<Int, Str>; sub build(): [Pure](Int) -> TupleRef<Int, Str>;".into());
    let good = "package F; sub row { [shift, 'ok'] } sub build { return sub { row(shift) } }";
    w.insert("F.pm", good.into());
    let r = w.analyze();
    assert!(r["F.pm"].issues().is_empty(), "{:?}", r["F.pm"].issues());
    let inline = good.replace("row(shift)", "[shift, 'ok']");
    w.insert("F.pm", inline.clone());
    assert!(w.analyze()["F.pm"].issues().is_empty());
    for broken in [
        inline.replace("sub { [shift, 'ok']", "sub { return ['bad', shift]"),
        good.replace("[shift, 'ok']", "['wrong', shift]"),
        good.replace("row(shift)", "row('bad')"),
        good.replace("row(shift)", "say 'log'; row(shift)"),
    ] {
        w.insert("F.pm", broken);
        assert!(!w.analyze()["F.pm"].issues().is_empty());
    }
}

#[test]
fn callbacks_and_union_results_check_the_returned_tuple_in_place() {
    let mut w = Workspace::default();
    w.insert(
        "Flow.pt",
        r#"package Flow;
        def Input: Type = +{ request.id: Str, request.trace?: Bool };
        def Result: Type = TupleRef<Int, Str> | TupleRef<Int, Int> | (Int) -> Str;
        sub run($f: [Pure](Input) -> Result): Int;
    "#
        .into(),
    );
    let src = "use Flow; Flow::run(sub { my $r=shift; [1,$r->{'request.id'}] });";
    w.insert("use.pl", src.into());
    let report = w.analyze();
    for r in report.values() {
        assert!(r.issues().is_empty(), "{:?}", r.issues());
    }
    for (bad, code) in [
        (src.replace("request.id", "request.typo"), "UnknownField"),
        (src.replace("[1,", "['bad',"), "TypeMismatch"),
    ] {
        w.insert("use.pl", bad);
        assert!(
            w.analyze()["use.pl"]
                .issues()
                .iter()
                .any(|d| d.code == code)
        );
    }
    w.insert(
        "Flow.pt",
        "package Flow; def In: Type = +{ request..key: Str };".into(),
    );
    assert!(
        w.analyze()["Flow.pt"]
            .issues()
            .iter()
            .any(|d| d.code == "InvalidType")
    );
}

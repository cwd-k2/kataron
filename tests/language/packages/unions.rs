use super::{analyze, has_issue, inferred};
use kataron::Workspace;

#[test]
fn native_and_mouse_members_of_a_union_narrow_by_isa() {
    let s = include_str!("../../../example/packages.pl");
    inferred(
        &analyze(s),
        &[("$obj", "App::Result::Err<Str> | App::Result::Ok<Int>")],
    );
    let broken = s.replace("$r->reason", "$r->unwrap");
    assert!(!analyze(&broken).issues().is_empty());
}

#[test]
fn residual_union_exposes_missing_return() {
    let s = r#"
        package Shop::A { def __PACKAGE__: Type; }
        package Shop::B { def __PACKAGE__: Type; }
        package Shop::C { def __PACKAGE__: Type; }
        def Choice: Type = Shop::A | Shop::B;
        sub run($u: Choice): Int {
            if ($u isa Shop::A) { return 1 }
            if ($u isa Shop::B) { return 2 }
        }
    "#;
    inferred(&analyze(s), &[]);
    let report = analyze(&s.replace("A | Shop::B;", "A | Shop::B | Shop::C;"));
    assert_eq!(report.issues()[0].code, "NonExhaustive");
    assert!(report.issues()[0].message.contains("Shop::C"));
}

#[test]
fn external_predicates_narrow_by_contract_across_modules() {
    let mut w = Workspace::default();
    w.insert(
        "lib/results.pt",
        include_str!("../../../ext/lib/results.pt").into(),
    );
    w.insert(
        "lib/Result/Ok.pt",
        include_str!("../../../ext/lib/Result/Ok.pt").into(),
    );
    w.insert(
        "lib/Result/Err.pt",
        include_str!("../../../ext/lib/Result/Err.pt").into(),
    );
    w.insert(
        "main.pl",
        r#"
        use results;
        my $r = @ARGV ? err('missing') : ok(42);
        if ($r->is_ok) { my $count = $r->unwrap; }
        else { my $reason = $r->unwrap_err; }
        if ($r->is_err) { my $error = $r->unwrap_err; }
    "#
        .into(),
    );
    let reports = w.analyze();
    inferred(
        &reports["main.pl"],
        &[("$count", "Int"), ("$reason", "Str"), ("$error", "Str")],
    );
    for report in reports.values() {
        inferred(report, &[]);
    }
}

#[test]
fn typed_match_handlers_must_accept_their_own_arm() {
    let src = r#"
        package Left {def __PACKAGE__:Type; sub name($self):Str {'left'}}
        package Right {def __PACKAGE__:Type;}
        sub show($x:Left|Right):Str {
            match($x, Left => sub($item): Str {$item->name}, Right=>sub($r){'right'})
        }
    "#;
    inferred(&analyze(src), &[("$item", "Object<Left>")]);
    has_issue(
        &src.replace(
            "sub($item): Str {$item->name}",
            "sub($item: Right): Str {'wrong'}",
        ),
        "TypeMismatch",
    );
}

#[test]
fn common_readers_specialize_and_accumulate_all_effects() {
    let source = r#"
        package A {def __PACKAGE__<T: Type>: Type; sub value[Pure]($self:__PACKAGE__): T;}
        package B {def __PACKAGE__<T: Type>: Type; sub value[Pure]($self:__PACKAGE__): T;}
        sub read_both[Pure]($r: A<Int>|B<Str>): Int | Str {
            my $both=$r->value;
            return $both;
        }
    "#;
    inferred(&analyze(source), &[("$both", "Int | Str")]);
    has_issue(
        &source.replacen("value[Pure]", "value[IO]", 1),
        "EffectMismatch",
    );
    has_issue(
        &source.replacen("value[Pure]", "other[Pure]", 1),
        "Unchecked",
    );
    has_issue(
        &source.replacen("$self:__PACKAGE__", "$self:__PACKAGE__, $arg:Int", 1),
        "ArityMismatch",
    );
}

#[test]
fn common_calls_check_each_contract_and_join_results() {
    let src = r#"
        package A {def __PACKAGE__: Type; sub run[Pure]($self, $x: Int): Int;}
        package B {def __PACKAGE__: Type; sub run[Pure]($self, $x: Num): Str;}
        sub use_it[Pure]($r: A|B): Int|Str {
            my $value=$r->run(42);
            return $value;
        }
    "#;
    inferred(&analyze(src), &[("$value", "Int | Str")]);
    has_issue(&src.replace("run(42)", "run(1.5)"), "TypeMismatch");
    has_issue(&src.replace("run(42)", "run()"), "ArityMismatch");
    has_issue(
        &src.replacen("run[Pure]", "run[State]", 1),
        "EffectMismatch",
    );
    let bounded = src.replace("$x: Int): Int;", "$x: Int): Int where $x > 0;");
    has_issue(&bounded.replace("run(42)", "run(0)"), "Unproven");
    inferred(&analyze(&bounded), &[]);
}

#[test]
fn union_writes_preserve_effects_and_each_receivers_type_arguments() {
    let methods = r#"
        class Left { field $n: Int :param; method put[State]($v: Int): Void { $n=$v; } }
        class Right { field $n: Int :param; method put[State]($v: Int): Void { $n=$v; } }
        sub update[State]($r: Left|Right): Void { $r->put(1); }
    "#;
    inferred(&analyze(methods), &[]);
    has_issue(
        &methods.replace("update[State]", "update[Pure]"),
        "EffectMismatch",
    );
    let generic = r#"
        package A { def __PACKAGE__<T: Type>: Type; sub accept($self: __PACKAGE__, $x:T): T; }
        package B { def __PACKAGE__<T: Type>: Type; sub accept($self: __PACKAGE__, $x:T): T; }
        sub run($r:A<Int> | B<Int>): Int|Str { $r->accept(42) }
    "#;
    inferred(&analyze(generic), &[]);
    has_issue(&generic.replace("B<Int>", "B<Str>"), "TypeMismatch");
}

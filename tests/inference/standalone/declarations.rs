use super::{codes, inferred, report};
use kataron::Workspace;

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
            include_str!("../../fixtures/packages/option.pl"),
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

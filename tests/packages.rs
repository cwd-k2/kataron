//! Exercise a common nominal model across Perl implementations and external interfaces.
use kataron::{Report, Workspace};

fn analyze(source: &str) -> Report {
    let mut w = Workspace::default();
    w.insert("main.pl", source.into());
    w.analyze().remove("main.pl").unwrap()
}

fn inferred(report: &Report, expected: &[(&str, &str)]) {
    assert!(report.issues().is_empty(), "{:?}", report.issues());
    for &(name, ty) in expected {
        let symbol = report
            .symbols()
            .iter()
            .find(|s| s.declaration && s.name == name)
            .unwrap_or_else(|| panic!("missing {name}"));
        assert_eq!(symbol.notation(), ty, "{name}");
    }
}

#[test]
fn ordinary_bless_checks_the_private_layout_and_preserves_subclasses() {
    let source = r#"
        package App::User {
            def __PACKAGE__: Type { id: Int }
            sub new($class, $id: Int): __CLASS__ { bless {id => $id}, $class }
            sub id($self): Int { $self->{id} }
        }
        package App::Admin;
        use parent -norequire, 'App::User';
        package main;
        my $user = App::Admin->new(42);
        my $id = $user->id;
    "#;
    inferred(
        &analyze(source),
        &[("$user", "Object<App::Admin>"), ("$id", "Int")],
    );
    let broken = source.replace("id => $id", "id => 'oops'");
    assert!(
        analyze(&broken)
            .issues()
            .iter()
            .any(|d| d.code == "TypeMismatch")
    );
}

const USER: &str = r#"
    package App::User {
        use Mouse;
        has id => (is => 'ro', isa => 'Int', required => 1);
        has name => (is => 'rw', isa => 'Str', required => 1);
        has parent => (is => 'ro', isa => __PACKAGE__);
        sub copy($self): __CLASS__ { ref($self)->new(id => $self->id, name => $self->name) }
        sub fixed($self): __PACKAGE__ { __PACKAGE__->new(id => $self->id, name => $self->name) }
        __PACKAGE__->meta->make_immutable;
    }
    package App::Admin { use Mouse; extends 'App::User'; }
    my $user = App::Admin->new(id => 1, name => 'A');
"#;

#[test]
fn lexical_and_dynamic_receivers_are_distinct() {
    let report = analyze(&format!(
        "{USER} my $a=$user->copy; my $b=$user->fixed; my $p=$user->parent;"
    ));
    inferred(
        &report,
        &[
            ("$a", "Object<App::Admin>"),
            ("$b", "Object<App::User>"),
            ("$p", "Object<App::User> | Undef"),
        ],
    );
    let broken = USER.replace("ref($self)", "__PACKAGE__");
    assert!(
        analyze(&broken)
            .issues()
            .iter()
            .any(|d| d.code == "TypeMismatch")
    );
}

#[test]
fn attributes_enforce_constructor_and_accessor_contracts() {
    for (expr, code) in [
        ("$user->name(42)", "TypeMismatch"),
        ("$user->id(42)", "ArityMismatch"),
        ("App::User->new(id => 1)", "MissingField"),
        ("App::User->new(id => 'bad', name => 'A')", "TypeMismatch"),
        (
            "my $bad: App::User = +{id => 1, name => 'A'}",
            "TypeMismatch",
        ),
    ] {
        let report = analyze(&format!("{USER} {expr};"));
        assert_eq!(
            report.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
            [code],
            "{expr}"
        );
    }
}

#[test]
fn package_and_method_parameters_specialize_independently() {
    let s = r#"
        package App::Box {
            use Mouse;
            def __PACKAGE__<T: Type>: Type { value: T }
            has value => (is => 'ro', required => 1);
            sub unwrap($self): T { $self->value }
            sub map<U: Type>($self, $f: (T) -> U): App::Box<U> {
                App::Box->new(value => $f->($self->value))
            }
        }
        my $box = App::Box->new(value => 42);
        my $text = $box->map(sub ($n: Int): Str { "value=$n" });
        my $value = $text->unwrap;
    "#;
    inferred(
        &analyze(s),
        &[
            ("$box", "App::Box<Int>"),
            ("$text", "App::Box<Str>"),
            ("$value", "Str"),
        ],
    );
}

#[test]
fn native_and_mouse_members_of_a_union_narrow_by_isa() {
    let s = include_str!("../example/packages.pl");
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
        include_str!("../ext/lib/results.pt").into(),
    );
    w.insert(
        "lib/Result/Ok.pt",
        include_str!("../ext/lib/Result/Ok.pt").into(),
    );
    w.insert(
        "lib/Result/Err.pt",
        include_str!("../ext/lib/Result/Err.pt").into(),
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
fn provider_and_builtin_attributes_share_one_constructor() {
    let mut w = Workspace::default();
    let rules = include_bytes!("../example/extension/kataron.rules.json");
    w.set_rules(kataron::rules::Rules::parse([rules.as_slice()]).unwrap());
    w.insert(
        "main.pl",
        format!("{USER} my $child=$user->copy; my $parent=$child->parent;"),
    );
    inferred(
        &w.analyze()["main.pl"],
        &[
            ("$child", "Object<App::Admin>"),
            ("$parent", "Object<App::User> | Undef"),
        ],
    );
}

#[test]
fn a_package_identity_can_appear_after_its_client_is_open() {
    let mut w = Workspace::default();
    w.insert("client.pl", "sub accept($x: Shop::Unit): Int { 1 }".into());
    let mut snapshot = w.snapshot();
    assert_eq!(
        snapshot.reports()["client.pl"].issues()[0].code,
        "InvalidSignature"
    );
    w.insert(
        "Shop/Unit.pm",
        "package Shop::Unit; sub new($class): __CLASS__ { bless {}, $class }".into(),
    );
    snapshot.update(&w, "Shop/Unit.pm");
    assert_eq!(snapshot.reports(), &w.analyze());
    inferred(&snapshot.reports()["client.pl"], &[]);
    w.insert("Shop/Unit.pm", "package Shop::Unit;".into());
    snapshot.update(&w, "Shop/Unit.pm");
    assert_eq!(snapshot.reports(), &w.analyze());
}

#[test]
fn named_native_parameters_do_not_rename_storage_or_readers() {
    let s = r#"
        class Counter {
            field $count: Int :param(initial) :reader(value);
            method copy(): __CLASS__ { __CLASS__->new(initial => $count) }
        }
        class Special :isa(Counter) {}
        my $copy=Special->new(initial => 10)->copy;
        my $value=$copy->value;
    "#;
    inferred(
        &analyze(s),
        &[("$copy", "Object<Special>"), ("$value", "Int")],
    );
    assert_eq!(
        analyze(&s.replace("initial => 10", "initial => 'oops'")).issues()[0].code,
        "TypeMismatch"
    );
}

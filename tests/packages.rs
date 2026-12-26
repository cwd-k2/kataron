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

fn has_issue(source: &str, code: &str) {
    let report = analyze(source);
    assert!(
        report.issues().iter().any(|d| d.code == code),
        "{source}: {:?}",
        report.issues()
    );
}

#[test]
fn bless_uses_the_declared_layout_even_without_a_type_annotation() {
    let mut w = Workspace::default();
    w.insert(
        "User.pm",
        "package User; def __PACKAGE__: Type { id: Int }".into(),
    );
    w.insert("main.pl", "my $u=bless {id=>1},'User';".into());
    let mut snap = w.snapshot();
    inferred(&snap.reports()["main.pl"], &[("$u", "Object<User>")]);
    w.insert(
        "User.pm",
        "package User; def __PACKAGE__: Type { id: Str }".into(),
    );
    snap.update(&w, "User.pm");
    assert_eq!(snap.reports(), &w.analyze());
    assert_eq!(snap.reports()["main.pl"].issues()[0].code, "TypeMismatch");
    w.insert("Other.pm", "package User; def __PACKAGE__: Type;".into());
    assert!(
        w.analyze()
            .values()
            .any(|r| r.issues().iter().any(|d| d.code == "InvalidType"))
    );
}

#[test]
fn private_fields_use_the_actual_type_arguments() {
    let source = r#"
        package App::Box {
            def __PACKAGE__<T: Type>: Type { value:T }
            sub read_int($other: App::Box<Int>): Int { $other->{value} }
        }
    "#;
    inferred(&analyze(source), &[]);
    has_issue(&source.replace("Box<Int>", "Box<Str>"), "TypeMismatch");
}

#[test]
fn field_initializers_stores_and_shadowing_use_lexical_bounds() {
    let source = r#"
        class Counter {
            field $n: Int :param = 0;
            method reset[State](): Void { $n = 1; }
            method display($n: Str): Str { $n }
        }
    "#;
    inferred(&analyze(source), &[]);
    has_issue(&source.replace("= 0", "= 'bad'"), "TypeMismatch");
    has_issue(&source.replace("= 1", "= 'bad'"), "TypeMismatch");
    has_issue(&source.replace("[State]", "[Pure]"), "EffectMismatch");
}

#[test]
fn attributes_with_no_constructor_input_still_have_a_constructor() {
    let s = r#"
        package User {
            use Mouse;
            has id => (is => 'ro', isa => 'Int', default => 1, init_arg => undef);
        }
        my $u=User->new();
        my $id=$u->id;
    "#;
    inferred(&analyze(s), &[("$u", "Object<User>"), ("$id", "Int")]);
    has_issue(&s.replace("new()", "new(id=>42)"), "Unchecked");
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
        "Unchecked",
    );
}

#[test]
fn opaque_interfaces_preserve_private_layouts_in_either_order() {
    for interface in ["A.pt", "Z.pt"] {
        let mut w = Workspace::default();
        w.insert(
            "User.pm",
            r#"
            package User;
            def __PACKAGE__: Type { id: Int }
            sub copy($self): __CLASS__ { $self }
            sub id($self): Int { $self->{id} }
        "#
            .into(),
        );
        let api = "package User; def __PACKAGE__: Type; sub copy($self: __PACKAGE__): __CLASS__;";
        w.insert(interface, api.into());
        w.insert("client.pl", "my $u = bless {id => 'bad'}, 'User';".into());
        let reports = w.analyze();
        inferred(&reports["User.pm"], &[]);
        inferred(&reports[interface], &[]);
        assert_eq!(reports["client.pl"].issues()[0].code, "TypeMismatch");
        for bad in [
            api.replace("__CLASS__", "__PACKAGE__"),
            api.replace("Type;", "Type { id: Str }"),
        ] {
            w.insert(interface, bad);
            assert!(
                w.analyze()
                    .values()
                    .any(|r| r.issues().iter().any(|d| d.code == "InterfaceConflict"))
            );
        }
    }
}

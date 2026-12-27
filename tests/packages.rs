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
        "ArityMismatch",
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

#[test]
fn attribute_producers_must_establish_the_storage_contract() {
    for producer in [
        "default => 'bad'",
        "default => sub { 'bad' }",
        "lazy => 1, default => sub { 'bad' }",
        "builder => 'build_n'",
    ] {
        let src = format!(
            r#"
            package Item {{
                use Mouse;
                def __PACKAGE__: Type {{ n: Int }}
                has n => (is => 'ro', {producer});
                sub build_n($self): Str {{ 'bad' }}
            }}
            my $n = Item->new->n;
        "#
        );
        has_issue(&src, "TypeMismatch");
        inferred(
            &analyze(&src.replace("'bad'", "42").replace(": Str", ": Int")),
            &[("$n", "Int")],
        );
    }
}

#[test]
fn native_required_is_independent_of_initialized() {
    let source = r#"
        class Meter {
            def __PACKAGE__: Type { n: Int }
            field $n :reader :param;
        }
        my $n = Meter->new()->n;
    "#;
    has_issue(source, "MissingField");
    inferred(
        &analyze(&source.replace("new()", "new(n => 1)")),
        &[("$n", "Int")],
    );
    let uninitialized = source.replace(" :param", "");
    has_issue(&uninitialized, "UninitializedField");
    for init in [" = 1;", "; ADJUST { $n = 1 }"] {
        inferred(
            &analyze(&uninitialized.replace(":reader;", &format!(":reader{init}"))),
            &[("$n", "Int")],
        );
    }
    has_issue(
        &uninitialized.replace(":reader;", ":reader; ADJUST { $n = 1 if rand() }"),
        "UninitializedField",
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
fn roles_supply_methods_and_attributes_without_changing_ancestry() {
    let source = r#"
      package Sized { use Mouse::Role; requires 'label';
          has size => (is=>'ro',isa=>'Int',required=>1);
          sub unit($self): Str {'g'}
      }
      package Box { use Mouse; with 'Sized'; sub label($self): Str {'box'} }
      package Parcel {use Mouse; extends 'Box';}
      my $p=Parcel->new(size=>2);
      my $s=$p->size;
      my $unit=$p->unit;
    "#;
    inferred(&analyze(source), &[("$s", "Int"), ("$unit", "Str")]);
    has_issue(&source.replace("size=>2", ""), "MissingField");
    has_issue(&source.replace("sub label", "sub other"), "MissingMethod");
    has_issue(
        &source.replace("with 'Sized'", "with 'UnknownRole'"),
        "Unchecked",
    );
    let conflict = format!(
        "package Weight {{ use Mouse::Role; sub unit($self): Str {{'kg'}} }} {}",
        source.replace("with 'Sized'", "with 'Sized', 'Weight'")
    );
    has_issue(&conflict, "RoleConflict");
    inferred(
        &analyze(&conflict.replace("sub label", "sub unit($self): Str {'g'} sub label")),
        &[],
    );
}

#[test]
fn construction_hooks_establish_presence_only_for_their_own_storage() {
    let mouse = r#"
      package Counter {
        use Mouse;
        def __PACKAGE__: Type { n: Int }
        has n => (is=>'ro',init_arg=>undef);
        sub BUILD($self,$args) { $self->{n} = 1; }
      }
      my $n=Counter->new->n;
    "#;
    inferred(&analyze(mouse), &[("$n", "Int")]);
    has_issue(&mouse.replace("= 1", "= 'oops'"), "TypeMismatch");
    has_issue(
        &mouse.replace("$self->{n} = 1", "$args->{n} = 1"),
        "UninitializedField",
    );
    let native = "class Meter; field $n: Int :reader; ADJUST { $n = 1 }";
    inferred(&analyze(native), &[]);
    has_issue(
        &native.replace("$n = 1", "my $n = 1; $n = 2"),
        "UninitializedField",
    );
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

#[test]
fn generated_writes_and_lazy_reads_are_not_pure() {
    let src = r#"
        package Item {
            use Mouse;
            has n => (is=>'rw',isa=>'Int',lazy=>1,default=>sub {42});
        }
        sub read[Pure]($i:Item): Int { $i->n }
    "#;
    has_issue(src, "EffectMismatch");
    has_issue(
        &src.replace("$i->n }", "$i->n(1) }").replace("lazy=>1,", ""),
        "EffectMismatch",
    );
}

#[test]
fn all_normal_exits_must_establish_the_field() {
    let native = |body: &str| format!("class Meter; field $n: Int :reader; ADJUST {{ {body} }}");
    for body in [
        "if (rand()) {if (rand()) {die 'x'} else {$n=1}} elsif(rand()) {$n=2} else {$n=3}",
        "if (rand()) {my $n=1} $n=2",
        "while (rand()) {last if rand(); $n=1} $n=2",
        "{my $n=1} $n=2",
        "die 'x' unless rand(); $n=2",
    ] {
        let r = analyze(&native(body));
        assert!(
            !r.issues().iter().any(|d| d.code == "UninitializedField"),
            "{body}: {:?}",
            r.issues()
        );
    }
    for body in [
        "while (rand()) {$n=1}",
        "if (rand()) {$n=1} elsif (rand()) {$n=2}",
        "if (rand()) {my $n=1} else {$n=2}",
        "$n=1; undef $n",
        "$n=1; while (rand()) {undef $n; last}",
        "my $r=\\$n; $$r=1",
        "my $r=\\$n; $n=1; undef $$r",
        "my $r=\\$n; my $s=$r; $n=1; unknown($s)",
    ] {
        has_issue(&native(body), "UninitializedField");
    }
    let wrong = native("if(rand()) {$n=1} else {$n='bad'}");
    has_issue(&wrong, "TypeMismatch");
    assert!(
        !analyze(&wrong)
            .issues()
            .iter()
            .any(|d| d.code == "UninitializedField")
    );
}

#[test]
fn construction_tracks_aliases_and_returns() {
    let build = |body: &str| {
        format!(
            "package Meter {{ use Mouse; def __PACKAGE__: Type {{ n: Int }} has n => (is=>'ro',init_arg=>undef); sub BUILD($self,$args) {{ {body} }} }}"
        )
    };
    for body in [
        "my $s=$self; $s->{n}=1",
        "for my $slot ($self->{n}) { $slot=1 }",
        "for ($self->{n}) { $_=1 }",
        "$_=1 for $self->{n}",
        "$self->{n}=1; for my $slot ($self->{n}) {my $slot=0}",
        "if (rand()) {$self->{n}=2; return} $self->{n}=1",
        "die 'x' if rand(); $self->{n}=1",
        "my $s=$self; $self=$args; $s->{n}=2",
        "{my $self=$args} $self->{n}=1",
    ] {
        let r = analyze(&build(body));
        assert!(
            !r.issues().iter().any(|d| d.code == "UninitializedField"),
            "{body}: {:?}",
            r.issues()
        );
    }
    for body in [
        "return if rand(); $self->{n}=1",
        "for my $slot ($self->{n}) { next if rand(); $slot=1 }",
        "for my $slot ($self->{n}) { my $slot=1 }",
        "$self->{n}=1; for ($self->{n}) {undef $_}",
        "for my $slot ($self->{n}) { return if rand(); $slot=1 }",
        "{ $self=$args; my $self=1 } $self->{n}=1",
        "while(rand()) {return} $self->{n}=1",
        "my $s=$self; $s=$args if rand(); $s->{n}=1",
        "my $s=$self; $s->{n}=1; delete $self->{n}",
        "$self->{n}=1; my $s=$self; delete $s->{n}",
        "$self->{n}=1; unknown($self)",
        "$self{n}=1",
        "my $r=\\$self->{n}; $self->{n}=1; undef $$r",
    ] {
        has_issue(&build(body), "UninitializedField");
    }
    has_issue(&build("my $s=$self; $s->{n}='bad'"), "TypeMismatch");
    has_issue(
        &build("for my $slot ($self->{n}) { $slot='bad' }"),
        "TypeMismatch",
    );
}

#[test]
fn role_edges_transform_the_exported_names() {
    let source = r#"
        package Measure {use Mouse::Role; sub size($self): Int { 42 }}
        package Sized {use Mouse::Role; with 'Measure' => {-alias=>{size=>'raw'},-excludes=>['size']};}
        package Base {use Mouse; sub size($self): Str {'parent'}}
        package Box {use Mouse; extends 'Base'; with 'Sized' => {-alias=>{raw=>'value'},-excludes=>'raw'};}
        my $box=Box->new;
        my $v=$box->value;
        my $s=$box->size;
    "#;
    inferred(&analyze(source), &[("$v", "Int"), ("$s", "Str")]);
    has_issue(&source.replace("$box->value", "$box->raw"), "Unchecked");
    has_issue(&source.replace("use Mouse", "use Moo"), "Unchecked");
    has_issue(&source.replace("with 'Sized'", "with $which"), "Unchecked");
}

#[test]
fn role_modifiers_need_a_target_and_around_can_replace_results() {
    for model in ["Moo", "Mouse"] {
        let source = format!(
            r#"
            package Trace {{use {model}::Role; before 'go' => sub {{}}; after 'go' => sub {{}};}}
            package Base {{use {model}; sub go($self): Int {{1}}}}
            package Child {{use {model}; extends 'Base'; with 'Trace';}}
            my $v=Child->new->go;
        "#
        );
        inferred(&analyze(&source), &[("$v", "Int")]);
        has_issue(&source.replace("sub go", "sub other"), "MissingMethod");
        has_issue(
            &source.replace(
                "with 'Trace';",
                "with 'Trace'; around 'go' => sub { 'bad' };",
            ),
            "TypeMismatch",
        );
    }
}

#[test]
fn method_existence_does_not_certify_an_opaque_accessor() {
    let source = r#"
        package Needs { use Moo::Role; requires qw(owner tags); }
        package Parent { use Moo; has owner => (is=>'ro',isa=>custom(), required=>1); }
        package Child { use Moo; extends 'Parent'; use constant tags => (); with 'Needs'; }
        my $name=Child->new->owner;
    "#;
    let r = analyze(source);
    assert!(
        !r.issues().iter().any(|i| i.code == "MissingMethod"),
        "{:?}",
        r.issues()
    );
    assert!(r.issues().iter().any(|i| i.code == "Unchecked"));
    has_issue(&source.replace("is=>'ro'", "is=>'bare'"), "MissingMethod");
    has_issue(
        &source.replace("constant tags", "constant others"),
        "MissingMethod",
    );
}

#[test]
fn opaque_role_accessor_shadows_parent_without_inheriting_its_type() {
    let r = analyze(
        r#"
        package Named { use Moo::Role; requires 'name'; }
        package Name { use Moo::Role; has name => (is=>'ro', isa=>check_str()); }
        package Parent { use Moo; sub name($self): Int { 10 } }
        package Child { use Moo; extends 'Parent'; with 'Name', 'Named'; }
        my $value=Child->new->name;
    "#,
    );
    assert!(
        !r.issues().iter().any(|i| i.code == "MissingMethod"),
        "{:?}",
        r.issues()
    );
    assert!(
        !r.symbols()
            .iter()
            .any(|s| s.name == "$value" && s.notation() == "Int")
    );
}

#[test]
fn construction_binds_the_original_perl_argument_slot() {
    for framework in ["Mouse", "Moo"] {
        let build = |body: &str| {
            format!(
                "package Meter {{ use {framework}; def __PACKAGE__: Type {{ n: Int }} has n => (is=>'ro',init_arg=>undef); sub BUILD {body} }}"
            )
        };
        for setup in [
            "{my $obj=shift;",
            "{my ($obj,$args)=@_;",
            "($obj,$args) {",
            "{my $obj=shift @_;",
        ] {
            let ok = build(&format!("{setup} $obj->{{n}}=1 }}"));
            let report = analyze(&ok);
            assert!(report.issues().is_empty(), "{ok}: {:?}", report.issues());
            let invalid = analyze(&ok.replace("=1 }", "='bad' }"));
            assert!(
                invalid.issues().iter().any(|d| d.code == "TypeMismatch"),
                "{ok}: {:?}",
                invalid.issues()
            );
            assert!(
                !invalid
                    .issues()
                    .iter()
                    .any(|d| d.code == "UninitializedField")
            );
        }
        for body in [
            "{my (undef,$obj)=@_; $obj->{n}=1}",
            "{my $first=shift; my $obj=shift; $obj->{n}=1}",
            "{my ($obj,$args)=@_; $obj=$args; $obj->{n}=1}",
            "{my ($obj,$args)=@_; {my ($tmp,$obj)=@_; $obj->{n}=1}}",
            "{my $obj=shift @other; $obj->{n}=1}",
            "{my ($obj,$args)=@_; return if rand(); $obj->{n}=1}",
        ] {
            has_issue(&build(body), "UninitializedField");
        }
    }
    has_issue(
        "class Meter; field $n: Int :reader; ADJUST { my ($x,$n)=(1,2); $n=3 }",
        "UninitializedField",
    );
}

#[test]
fn role_construction_requires_the_consumer_to_supply_methods() {
    for framework in ["Moo", "Mouse"] {
        for receiver in ["{my $self=shift;", "($self) {"] {
            let source = format!(
                "package R {{use {framework}::Role; requires 'token'; sub BUILD {receiver} $self->token }} }}"
            );
            let r = analyze(&source);
            assert!(r.issues().is_empty(), "{source}: {:?}", r.issues());
            let req = r.requirements_at(source.find("BUILD").unwrap());
            assert!(
                req.is_some_and(|req| req.contains("arg 1: token/0")),
                "{source}: {req:?}"
            );
        }
    }
}

#[test]
fn construction_intersects_only_reachable_loop_exits() {
    let native = |body: &str| format!("class Meter; field $n: Int :reader; ADJUST {{ {body} }}");
    for body in [
        "for my $slot ($n) { $slot=1 }",
        "do { $n=1 } while 0",
        "while (1) {$n=1; last}",
        "for (;;) { if (rand()) {die 'no'} $n=1; last }",
        "for (1) {next} continue {$n=1}",
        "for (1) {$n=2; last} continue {undef $n}",
        "for (qw(a b)) { $n=1; redo if rand(); last }",
        "$n=1; for my $n (1) {undef $n}",
        "$n=1; while (0) { undef $n }",
        "$n=1; for (my $n=0; $n<2; ++$n) {undef $n}",
        "OUT: while (1) {while (1) { $n=1; last OUT }}",
        "for ($n=1; 0; ) { undef $n }",
    ] {
        let r = analyze(&native(body));
        assert!(
            !r.issues().iter().any(|i| i.code == "UninitializedField"),
            "{body}: {:?}",
            r.issues()
        );
    }
    for body in [
        "for my $slot ($n) { next; $slot=1 }",
        "$n=1; for my $slot ($n) { undef $slot }",
        "{ last; $n=1 }",
        "do { undef $n } until 1",
        "while (rand()) { $n=1; last }",
        "while (1) {last if rand(); $n=1; last}",
        "for (1) {next if rand(); $n=1}",
        "for (1) { $n=1 } continue { undef $n }",
        "for my $x (@unknown) {$n=1}",
        "OUT: while (1) { while (1) { last OUT } $n=1 }",
        "for (1) { my $n=1 }",
    ] {
        has_issue(&native(body), "UninitializedField");
    }
    has_issue(&native("for my $slot ($n) { $slot='bad' }"), "TypeMismatch");
    has_issue(
        &native("for (1) {next} continue {$n='bad'}"),
        "TypeMismatch",
    );
}

#[test]
fn effective_modifiers_stop_at_the_selected_implementation() {
    for framework in ["Moo", "Mouse"] {
        let source = format!(
            r#"
            package Base {{ use {framework}; sub cost($self): Int {{1}} around 'cost' => sub {{ 3 }}; }}
            package Empty {{use {framework}::Role;}}
            package Own {{ use {framework}; extends 'Base'; with 'Empty'; sub cost($self): Int {{2}} }}
            package Fixed {{ use {framework}::Role; sub cost($self): Int {{4}} }}
            package ViaRole {{ use {framework}; extends 'Base'; with 'Fixed'; }}
            my $direct=Own->new->cost;
            my $role=ViaRole->new->cost;
        "#
        );
        inferred(&analyze(&source), &[("$direct", "Int"), ("$role", "Int")]);
        has_issue(&source.replace("sub cost($self): Int {2}", ""), "Unchecked");
        has_issue(
            &source.replace("with 'Fixed';", "with 'Fixed'; around 'cost' => sub {5};"),
            "Unchecked",
        );
    }
}

#[test]
fn parallel_copies_preserve_receiver_and_reference_identity() {
    let build = |body: &str| {
        format!(
            "package Item {{use Mouse; def __PACKAGE__: Type {{n:Int}} has n=>(is=>'ro',init_arg=>undef); sub BUILD($self,$args) {{ {body} }} }}"
        )
    };
    for body in [
        "my ($s)=($self); $s->{n}=1",
        "my (undef,$s)=($args,$self); $s->{n}=1",
        "my (undef,$s)=([],$self); $s->{n}=1",
        "my (undef,$s)=({a=>1},$self); $s->{n}=1",
        "my $s=(($self)); $s->{n}=1",
        "my ($a,$b)=($self,$args); ($a,$b)=($b,$a); $b->{n}=1",
        "my ($other,$self)=($self,$args); $other->{n}=1",
    ] {
        let r = analyze(&build(body));
        assert!(
            !r.issues().iter().any(|d| d.code == "UninitializedField"),
            "{body}: {:?}",
            r.issues()
        );
    }
    for body in [
        "$self->{n}=1; my ($s)=($self); delete $s->{n}",
        "$self->{n}=1; my ($s)=(@args,$self); delete $s->{n}",
        "$self->{n}=1; my ($a,$b)=($self,$args); ($a,$b)=($b,$a); delete $b->{n}",
        "my ($a,$b)=($self,$args); ($a,$b)=($b,$a); $a->{n}=1",
        "my ($ref)=(\\$self->{n}); $self->{n}=1; undef $$ref",
        "my ($a,$b)=(@args,$self); $b->{n}=1",
        "my ($a,$b)=($self,$self=$args); $a->{n}=1",
        "$self->{n}=1; my $s=rand() ? $self : $args; delete $s->{n}",
    ] {
        has_issue(&build(body), "UninitializedField");
    }
    let r = analyze(&build("my ($s)=($self); $s->{n}='bad'"));
    assert!(r.issues().iter().any(|d| d.code == "TypeMismatch"));
    assert!(!r.issues().iter().any(|d| d.code == "UninitializedField"));
}

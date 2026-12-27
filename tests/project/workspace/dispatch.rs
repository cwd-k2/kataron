use super::compare;
use kataron::Workspace;

#[test]
fn inherited_lookup_depends_on_the_missing_override() {
    let mut w = Workspace::default();
    w.insert(
        "base",
        "package Base; sub label($self: Any): Int { 1 }".into(),
    );
    w.insert("sub", "package Child; use parent 'Base';".into());
    w.insert("other", "package Other; sub label { 1 }".into());
    w.insert("client", "my $i: Int = Child->label();".into());
    let mut s = w.snapshot();
    assert!(s.reports()["client"].issues().is_empty());
    for (method, errors) in [("sub label($self: Any): Str { 's' }", 1), ("", 0)] {
        w.insert("sub", format!("package Child; use parent 'Base'; {method}"));
        s.update(&w, "sub");
        compare(&w, &s, &["sub", "client"]);
        assert_eq!(s.reports()["client"].issues().len(), errors);
    }
    w.insert("sub", "package Child; use parent qw(Base Other);".into());
    s.update(&w, "sub");
    compare(&w, &s, &["sub", "client"]);
    assert!(s.reports()["client"].issues().is_empty());
    w.insert("sub", "package Child; our @ISA=parents();".into());
    s.update(&w, "sub");
    compare(&w, &s, &["sub", "client"]);
    assert_eq!(s.reports()["client"].issues()[0].code, "Unchecked");
}

#[test]
fn adding_and_removing_an_override_rechecks_external_receivers() {
    let mut w = Workspace::default();
    w.insert("source", "package HTTP::Request;".into());
    w.insert(
        "client",
        r#"
use HTTP::Request::Common qw(GET);
my $req=GET('https://example.test');
my $verb: Str = $req->method;
sub send_request { my $x=shift; $x->method }
send_request($req);
"#
        .into(),
    );
    let mut s = w.snapshot();
    assert!(s.reports()["client"].issues().is_empty());
    let client = &s.reports()["client"];
    assert!(
        client
            .symbols()
            .iter()
            .any(|s| client.dispatch_at(s.span.start).is_some())
    );
    assert!(
        client
            .symbols()
            .iter()
            .any(|s| client.requirements_at(s.span.start).is_some())
    );
    for (member, expected) in [("sub method($self: Any): Int {1}", 1), ("", 0)] {
        w.insert("source", format!("package HTTP::Request; {member}"));
        s.update(&w, "source");
        compare(&w, &s, &["source", "client"]);
        let issues = &s.reports()["client"].issues();
        assert_eq!(issues.len(), expected, "{issues:?}");
        assert!(issues.iter().all(|d| d.code == "TypeMismatch"));
    }
}

#[test]
fn projected_member_result_tracks_edits_even_if_the_wrapper_signature_is_open() {
    let mut w = Workspace::default();
    w.insert(
        "model",
        "package Product; sub new {bless +{},shift} sub price {42}".into(),
    );
    w.insert(
        "service",
        "package Service; sub amount {my $p=shift; $p->price}".into(),
    );
    w.insert("client", "my $x: Int=Service::amount(Product->new);".into());
    let mut s = w.snapshot();
    assert!(
        s.reports()["client"].issues().is_empty(),
        "{:?}",
        s.reports()["client"].issues()
    );
    for body in ["'quote'", "1"] {
        w.insert(
            "model",
            format!("package Product; sub new {{bless +{{}},shift}} sub price {{{body}}}"),
        );
        s.update(&w, "model");
        compare(&w, &s, &["model", "client"]);
        assert_eq!(
            s.reports()["client"].issues().len(),
            usize::from(body != "1")
        );
    }
}

#[test]
fn changing_only_mro_rechecks_consumers() {
    let mut w = Workspace::default();
    w.insert("parents","package A; sub amount { 'str' } package B; use parent 'A'; package C; use parent 'A'; sub amount { 2 }".into());
    w.insert(
        "policy",
        "package D; use parent qw(B C); use mro 'dfs';".into(),
    );
    w.insert("client", "my $v: Int = D->amount;".into());
    let mut s = w.snapshot();
    assert_eq!(s.reports()["client"].issues().len(), 1);
    w.insert(
        "policy",
        "package D; use parent qw(B C); use mro 'c3';".into(),
    );
    s.update(&w, "policy");
    compare(&w, &s, &["policy", "client"]);
    assert!(s.reports()["client"].issues().is_empty());
}

#[test]
fn package_layout_edits_wake_bless_and_callers_but_skip_unrelated_bodies() {
    let mut w = Workspace::default();
    let contract = "package Thing; def __PACKAGE__: Type { id: Int }";
    w.insert("Thing.pm", contract.into());
    w.insert("factory", "sub make { bless +{ id=>1 }, 'Thing' }".into());
    w.insert("client", "my $x=make();".into());
    w.insert("other", "my $text='Thing';".into());
    let mut s = w.snapshot();
    for ty in ["Str", "Int"] {
        w.insert("Thing.pm", contract.replace("Int", ty));
        s.update(&w, "Thing.pm");
        compare(&w, &s, &["Thing.pm", "factory", "client"]);
        assert_eq!(s.reports()["factory"].issues().is_empty(), ty == "Int");
    }
}

#[test]
fn identity_misses_and_role_requirements_track_removal_and_repair() {
    let mut w = Workspace::default();
    w.insert("client", "sub accept($x: Shop::Unit): Int {1}".into());
    w.insert("other", "my $s='Shop::Unit';".into());
    let mut snapshot = w.snapshot();
    for declaration in [
        "sub new($class): __CLASS__ { bless +{}, $class }",
        "",
        "sub new($class): __CLASS__ { bless +{}, $class }",
    ] {
        w.insert("unit", format!("package Shop::Unit; {declaration}"));
        snapshot.update(&w, "unit");
        compare(&w, &snapshot, &["client", "unit"]);
    }
    w.insert(
        "role",
        "package HasPrice; use Mouse::Role; requires 'price';".into(),
    );
    w.insert(
        "product",
        "package Product; use Mouse; with 'HasPrice';".into(),
    );
    let mut s = w.snapshot();
    assert!(
        s.reports()["product"]
            .issues()
            .iter()
            .any(|d| d.code == "MissingMethod")
    );
    for method in ["sub price($self): Int {1}", ""] {
        w.insert(
            "product",
            format!("package Product; use Mouse; with 'HasPrice'; {method}"),
        );
        s.update(&w, "product");
        assert_eq!(s.reports(), &w.analyze());
        assert_eq!(
            s.reports()["product"].issues().is_empty(),
            !method.is_empty()
        );
    }
}

#[test]
fn role_graph_add_remove_cycle_and_repair_match_cold_reports() {
    let mut w = Workspace::default();
    w.insert(
        "outer",
        "package Outer; use Mouse::Role; with 'Inner';".into(),
    );
    w.insert("model", "package Product; use Mouse; with 'Outer';".into());
    w.insert("client", "my $v:Int=Product->new->price;".into());
    w.insert(
        "independent",
        "package Independent; sub price { 42 }".into(),
    );
    let mut s = w.snapshot();
    for body in [
        Some("sub price($self): Int { 1 }"),
        Some("sub price($self): Str {'bad'}"),
        Some("with 'Outer';"),
        None,
        Some("sub price($self): Int { 3 }"),
    ] {
        if let Some(body) = body {
            w.insert("inner", format!("package Inner; use Mouse::Role; {body}"));
        } else {
            w.docs.remove("inner");
        }
        s.update(&w, "inner");
        assert!(!s.rechecked().contains("independent"));
        assert_eq!(s.reports(), &w.analyze());
    }
}

#[test]
fn replacing_an_inherited_wrapper_revokes_and_restores_result_evidence() {
    let mut w = Workspace::default();
    w.insert(
        "base",
        "package Base; use Moo; sub cost($self): Int {1} around 'cost' => sub { 3 };".into(),
    );
    w.insert("role", "package Cost; use Moo::Role;".into());
    w.insert(
        "model",
        "package Product; use Moo; extends 'Base'; with 'Cost';".into(),
    );
    w.insert("consumer", "my $v:Int=Product->new->cost;".into());
    w.insert("noise", "package Other; sub cost {0}".into());
    let mut state = w.snapshot();
    for own in [true, false, true] {
        let definition = if own {
            "sub cost($self): Int { 2 }"
        } else {
            ""
        };
        w.insert("role", format!("package Cost; use Moo::Role; {definition}"));
        state.update(&w, "role");
        assert_eq!(state.reports(), &w.analyze());
        assert!(!state.rechecked().contains("noise"));
        assert_eq!(state.reports()["consumer"].issues().is_empty(), own);
    }
}

#[test]
fn adding_a_wrapper_revokes_boolean_narrowing_and_repair_restores_it() {
    let mut ws = Workspace::default();
    ws.insert("Okay.pt", "package Okay; def __PACKAGE__: Type; def Yes: Type = Bool { $_ }; sub ready($self: __PACKAGE__): Yes; sub value($self: __PACKAGE__): Int;".into());
    ws.insert("Empty.pt", "package Empty; def __PACKAGE__: Type; def No: Type = Bool { !$_ }; sub ready($self: __PACKAGE__): No;".into());
    ws.insert(
        "reader",
        "sub read_it($r: Okay | Empty) { if ($r->ready) { my $v = $r->value; } }".into(),
    );
    ws.insert("noise", "sub value { 2 }".into());
    let mut state = ws.snapshot();
    assert!(state.reports().values().all(|r| r.issues().is_empty()));
    for modified in [true, false, true, false] {
        if modified {
            ws.insert(
                "wrapper",
                "package Empty; use Moo; around 'ready' => sub { !!1 };".into(),
            );
        } else {
            ws.docs.remove("wrapper");
        }
        state.update(&ws, "wrapper");
        assert_eq!(state.reports(), &ws.analyze());
        assert!(!state.rechecked().contains("noise"));
        let r = &state.reports()["reader"];
        assert_eq!(
            r.issues()
                .iter()
                .any(|d| d.message.contains("unresolved method value")),
            modified
        );
        let v = r
            .symbols()
            .iter()
            .find(|s| s.name == "$v" && s.declaration)
            .unwrap();
        assert_eq!(v.notation(), if modified { "Unchecked" } else { "Int" });
    }
}

#[test]
fn interpolation_tracks_inherited_overloads_overrides_and_modifiers() {
    let mut ws = Workspace::default();
    ws.insert(
        "Sink.pt",
        "package Sink; sub write_text[Pure]($item: Interpolated): Str;".into(),
    );
    ws.insert("Base.pt","package Base; def __PACKAGE__: Type; sub text[Pure]($s: __PACKAGE__, $o: Undef, $f: Str): Str;".into());
    ws.insert(
        "Child.pt",
        "package Child; def __PACKAGE__: Type; sub child[Pure](): __PACKAGE__;".into(),
    );
    ws.insert("family", "package Child; use parent 'Base';".into());
    ws.insert(
        "user",
        "sub show[Pure](): Str { Sink::write_text(Child::child()) }".into(),
    );
    ws.insert("unrelated", "sub text {42}".into());
    let mut s = ws.snapshot();
    assert!(!s.reports()["user"].issues().is_empty());
    let mapping = r#"package Base; use overload '""' => 'text';"#;
    for (source, valid) in [
        (mapping, true),
        (r#"package Base; use overload '""' => 'missing';"#, false),
        (mapping, true),
        (
            r#"package Base; use overload '""' => 'text'; package Child; use Moo; around 'text' => sub { 'x' };"#,
            false,
        ),
        (mapping, true),
        (
            r#"package Base; use overload '""' => 'text'; package Child; sub text { [] }"#,
            false,
        ),
        (mapping, true),
        ("", false),
        (mapping, true),
    ] {
        if source.is_empty() {
            ws.docs.remove("mapping");
        } else {
            ws.insert("mapping", source.into());
        }
        s.update(&ws, "mapping");
        assert_eq!(s.reports(), &ws.analyze(), "{source}");
        assert_eq!(
            s.reports()["user"].issues().is_empty(),
            valid,
            "{source} {:?}",
            s.reports()["user"].issues()
        );
        assert!(!s.rechecked().contains("unrelated"));
    }
}

#[test]
fn reopened_packages_combine_wrappers_and_do_not_retain_dynamic_results() {
    let mut w = Workspace::default();
    w.insert(
        "base",
        "package Item; use Moo; def __PACKAGE__: Type; sub price($self): Int {1}".into(),
    );
    w.insert(
        "z",
        "package Item; use Moo; before 'price' => sub {};".into(),
    );
    w.insert(
        "user",
        "sub bill($item: Item) {my $price=$item->price;}".into(),
    );
    w.insert("other", "sub price {1}".into());
    let mut s = w.snapshot();
    for (patch, known) in [
        ("around 'price' => sub {2};", false),
        ("after 'price' => sub {};", true),
        ("around $name => sub {2};", false),
        ("with $role;", false),
        ("", true),
    ] {
        w.insert("a", format!("package Item; use Moo; {patch}"));
        s.update(&w, "a");
        assert_eq!(s.reports(), &w.analyze());
        assert!(!s.rechecked().contains("other"));
        let r = &s.reports()["user"];
        let result = r
            .symbols()
            .iter()
            .find(|s| s.name == "$price" && s.declaration)
            .unwrap();
        assert_eq!(
            result.notation(),
            if known { "Int" } else { "Unchecked" },
            "{patch} {:?}",
            r.issues()
        );
        if !known {
            assert!(r.issues().iter().any(|i| i.code == "Unchecked"));
        }
    }
}

#[test]
fn role_applications_keep_their_own_transformations_across_sources() {
    let mut w = Workspace::default();
    w.insert("roles","package Left {use Mouse::Role; sub price($self): Int {2}} package Right {use Mouse::Role; sub qty($self): Int {3}}".into());
    w.insert("a", "package Item; use Mouse; def __PACKAGE__: Type; with 'Left' => +{-alias=>+{price=>'unit'},-excludes=>'price'};".into());
    w.insert(
        "z",
        "package Item; use Mouse; before 'unit' => sub {};".into(),
    );
    w.insert(
        "user",
        "sub total($item: Item) {my $p=$item->unit; my $q=$item->qty;}".into(),
    );
    w.insert("other", "sub qty { 'x' }".into());
    let mut s = w.snapshot();
    for (patch, known) in [
        ("with 'Right';", true),
        ("with 'Missing';", false),
        ("with 'Right';", true),
        ("", false),
        ("with 'Right';", true),
    ] {
        w.insert("b", format!("package Item; use Mouse; {patch}"));
        s.update(&w, "b");
        assert_eq!(s.reports(), &w.analyze());
        assert!(!s.rechecked().contains("other"));
        assert!(
            !s.reports()
                .values()
                .flat_map(|r| r.issues())
                .any(|i| i.code == "RoleConflict")
        );
        let user = &s.reports()["user"];
        assert_eq!(
            user.issues().is_empty(),
            known,
            "{patch} {:?}",
            user.issues()
        );
        if known {
            for var in ["$p", "$q"] {
                assert!(
                    user.symbols()
                        .iter()
                        .any(|s| s.name == var && s.declaration && s.notation() == "Int")
                );
            }
        }
    }
}

#[test]
fn opaque_reader_shape_is_independent_of_the_value_contract() {
    let mut w = Workspace::default();
    w.insert(
        "use",
        r#"
    package Item;
    sub pack_it {my ($x,@tail)=@_;return (@tail,42)}
    sub read_it {my $self=shift;my ($end)=pack_it($self->items);return $end}
    sub unrelated {1}
    "#
        .into(),
    );
    w.insert("other", "my $v=Item::unrelated()".into());
    let mut s = w.snapshot();
    for (decl, known) in [
        ("has items=>(is=>'ro');", true),
        ("has attr=>(is=>'bare',clearer=>'items');", false),
        ("has items=>(is=>'ro');around items=>sub {()};", false),
        ("has items=>(is=>'ro');", true),
    ] {
        w.insert("class", format!("package Item; use Moo; {decl}"));
        s.update(&w, "class");
        assert_eq!(s.reports(), &w.analyze());
        if decl.contains("clearer") {
            assert!(!s.rechecked().contains("other"), "{:?}", s.rechecked());
        }
        let r = &s.reports()["use"];
        let end = r
            .symbols()
            .iter()
            .find(|s| s.name == "$end" && s.declaration)
            .unwrap();
        assert_eq!(end.notation() == "Int", known, "{decl} {}", end.notation());
    }
}

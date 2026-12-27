use super::{analyze, has_issue, inferred};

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
fn role_edges_transform_the_exported_names() {
    let source = r#"
        package Measure {use Mouse::Role; sub size($self): Int { 42 }}
        package Sized {use Mouse::Role; with 'Measure' => +{-alias=>+{size=>'raw'},-excludes=>['size']};}
        package Base {use Mouse; sub size($self): Str {'parent'}}
        package Box {use Mouse; extends 'Base'; with 'Sized' => +{-alias=>+{raw=>'value'},-excludes=>'raw'};}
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

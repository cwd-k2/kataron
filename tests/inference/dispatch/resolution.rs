use super::{analyze, inferred};

#[test]
fn c3_diamond_and_override_order() {
    let r = analyze(
        "package A;sub v { 'a' } package B;use parent 'A'; package C;use parent 'A';sub v {1} package D;use base qw(B C);use mro 'c3';my $v=D->v;",
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    inferred(&r, "$v", "Int");
}

#[test]
fn conflicting_orders_and_cycles_are_open() {
    for deps in [
        "package B;use base 'D';",
        "package B;use mro 'c3';use base qw(A C);package C; use base 'A';",
    ] {
        let r = analyze(&format!(
            "package A;sub v {{1}} {deps} package D; use mro 'c3'; use base qw(B C); D->v;"
        ));
        assert!(
            r.issues()
                .iter()
                .any(|d| d.message == "unresolved method v"),
            "{:?}",
            r.issues()
        );
    }
}

#[test]
fn structural_members_are_checked_through_wrappers() {
    let r = analyze(
        r#"
use Kataron;
package Cart;
sub new { bless +{}, shift }
sub charge($self: Any, $n: Int): Int { $n }
package main;
sub bill { my $cart=shift; $cart->charge(30) }
sub wrap { my $p=shift; bill($p) }
sub broken { my $x=shift; $x->charge("thirty") }
wrap(Cart->new);
broken(Cart->new);
wrap('Other');
"#,
    );
    assert!(
        r.symbols()
            .iter()
            .filter_map(|s| r.requirements_at(s.span.start))
            .filter(|v| v.contains("arg 1: charge/1"))
            .count()
            >= 3,
        "{:?}",
        r
    );
    assert_eq!(r.issues().len(), 2, "{:?}", r.issues());
    assert!(
        r.issues()
            .iter()
            .any(|d| d.code == "TypeMismatch" && d.message.contains("charge"))
    );
    assert!(
        r.issues()
            .iter()
            .any(|d| d.code == "Unchecked" && d.message.contains("charge/1"))
    );
}

#[test]
fn changed_arguments_and_dynamic_members_are_not_contracts() {
    for expr in ["$v='Unknown'; $v->total", "$v->$method", "$v->cost(@items)"] {
        let r = analyze(&format!("sub f {{ my $v=shift; {expr} }}"));
        assert!(
            r.issues().iter().any(|d| d.code == "Unchecked"),
            "{expr}: {:?}",
            r
        );
    }
}

#[test]
fn block_scope_and_static_dispatch_preserve_storage() {
    let r = analyze(
        r#"
package First;
sub code { 4 }
{ package Second; sub code { "ok" } }
sub item { code() }
my $name = 'Second';
my $str = $name->code;
my $n = item();
my $obj = 'Second'->code;
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    inferred(&r, "$str", "Str");
    inferred(&r, "$obj", "Str");
    inferred(&r, "$n", "Int");
}

#[test]
fn builders_respect_class_and_inherited_constructor() {
    let r = analyze(
        r#"
package Parent;
sub new { bless +{units=>3},shift }
package Box;
use parent 'Parent';
use Test2::Util::HashBase qw/units -sku/;
package main;
my $n=Box->new->units;
Box->new->set_units(4);
Box->new->set_sku('x');
"#,
    );
    inferred(&r, "$n", "Int");
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].message, "set_sku is a read-only setter");
}

#[test]
fn external_objects_are_not_storage_types() {
    let r = analyze(
        r#"
use HTTP::Request::Common qw(GET);
my $req=GET('https://example.test');
$req->{private}=1;
my $verb=$req->method;
my $ok=$req->headers->content_length;
my $unknown=$req->missing;
"#,
    );
    inferred(&r, "$verb", "Str");
    inferred(&r, "$ok", "Int | Undef");
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].message, "unresolved method missing");
}

#[test]
fn external_assumptions_do_not_override_explicit_contracts() {
    let r = analyze(
        r#"use Kataron; package HTTP::Response;
sub code($obj:Any): Str { 'ok' }
my $x=HTTP::Response->code;
"#,
    );
    inferred(&r, "$x", "Str");
}

#[test]
fn next_method_uses_the_inherited_signature() {
    let r = analyze(
        "package Base; sub label { 1 } package X; use parent 'Base'; use mro 'c3'; sub label { my $v = shift; $v->next::method() } my $x = X->label;",
    );
    inferred(&r, "$x", "Int");
    assert!(r.issues().is_empty(), "{:?}", r.issues());
}

#[test]
fn opaque_ancestry_keeps_the_known_lookup_prefix() {
    let r = analyze(
        "package Root;sub hidden { 3 } package Parent;our @ISA=choose();sub public { 'ok' } package Child;use parent 'Parent';my $ok=Child->public;Child->hidden;",
    );
    inferred(&r, "$ok", "Str");
    assert!(
        r.issues()
            .iter()
            .any(|d| d.message == "unresolved method hidden")
    );
}

#[test]
fn abstract_base_method_does_not_hide_reachable_code() {
    let r = analyze(
        r#"
package Base;
sub read_item { die 'abstract' }
sub process { my $self=shift; my $value=$self->read_item; my $n=4; $n+'invalid' }
package Child;
use parent 'Base';
sub read_item { 1 }
Child->process;
"#,
    );
    inferred(&r, "$n", "Int");
    assert!(
        r.issues().iter().any(|d| d.code == "TypeMismatch"),
        "{:?}",
        r.issues()
    );
}

#[test]
fn dispatch_root_selects_order_and_next_always_uses_c3() {
    let r = analyze(
        r#"
package A; sub value { 'root' } sub visit { 'root' }
package B; use parent 'A'; use mro 'c3';
package C; use parent 'A'; sub value { 1 } sub visit { 2 }
package Leaf; use parent qw(B C);
sub visit { my ($self) = shift; $self->next::method() }
my $first = Leaf->value;
my $next = Leaf->visit;
package Other; use mro 'c3'; use parent qw(B C); my $other = Other->value;
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    inferred(&r, "$first", "Str");
    inferred(&r, "$next", "Int");
    inferred(&r, "$other", "Int");
}

#[test]
fn accessors_require_the_declaring_provider_and_ignore_defaults() {
    let r = analyze(
        r#"
package Model; use parent 'DBIx::Class';
__PACKAGE__->mk_classdata('status','ready');
Model->status;
Model->ready;
package Unrelated;
__PACKAGE__->mk_classdata('status');
Unrelated->status;
"#,
    );
    for name in ["status", "ready"] {
        assert_eq!(
            r.issues()
                .iter()
                .filter(|d| d.message == format!("unresolved method {name}"))
                .count(),
            1,
            "{:?}",
            r.issues()
        );
    }
}

#[test]
fn conditional_invocants_require_agreement_and_an_unconsumed_input() {
    let r = analyze(
        r#"
package Parser;
sub size { 5 }
sub run { my $inv=ref $_[0] ? ref shift : shift; my $good=$inv->size; }
sub later { shift; my $inv=ref $_[0] ? ref shift : shift; my $late=$inv->size; }
sub mixed { my $inv=ref $_[0] ? ref shift : 'Other'; my $mixed=$inv->size; }
"#,
    );
    inferred(&r, "$good", "Int");
    inferred(&r, "$late", "Unchecked");
    inferred(&r, "$mixed", "Unchecked");
}

use kataron::{Report, Workspace};
fn analyze(s: &str) -> Report {
    let mut w = Workspace::default();
    w.insert("test.pl", s.into());
    w.analyze().remove("test.pl").unwrap()
}
fn inferred(r: &Report, name: &str, want: &str) {
    let s = r
        .symbols
        .iter()
        .find(|s| s.name == name && s.declaration)
        .unwrap();
    assert_eq!(s.notation(), want, "{name}: {:?}", r.issues);
}
#[test]
fn c3_diamond_and_override_order() {
    let r = analyze(
        "package A;sub v { 'a' } package B;use parent 'A'; package C;use parent 'A';sub v {1} package D;use base qw(B C);use mro 'c3';my $v=D->v;",
    );
    assert!(r.issues.is_empty(), "{:?}", r.issues);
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
            r.issues.iter().any(|d| d.message == "unresolved method v"),
            "{:?}",
            r.issues
        );
    }
}

#[test]
fn structural_members_are_checked_through_wrappers() {
    let r = analyze(
        r#"
use Kataron;
package Cart;
sub new { bless {}, shift }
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
        r.requirements
            .values()
            .filter(|v| v.contains("arg 1: charge/1"))
            .count()
            >= 3,
        "{:?}",
        r.requirements
    );
    assert_eq!(r.issues.len(), 2, "{:?}", r.issues);
    assert!(
        r.issues
            .iter()
            .any(|d| d.code == "TypeMismatch" && d.message.contains("charge"))
    );
    assert!(
        r.issues
            .iter()
            .any(|d| d.code == "Unchecked" && d.message.contains("charge/1"))
    );
}

#[test]
fn changed_arguments_and_dynamic_members_are_not_contracts() {
    for expr in ["$v='Unknown'; $v->total", "$v->$method", "$v->cost(@items)"] {
        let r = analyze(&format!("sub f {{ my $v=shift; {expr} }}"));
        assert!(
            r.issues.iter().any(|d| d.code == "Unchecked"),
            "{expr}: {:?}",
            r.requirements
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
    assert!(r.issues.is_empty(), "{:?}", r.issues);
    inferred(&r, "$str", "Str");
    inferred(&r, "$obj", "Str");
    inferred(&r, "$n", "Int");
}

#[test]
fn builders_respect_class_and_inherited_constructor() {
    let r = analyze(
        r#"
package Parent;
sub new { bless {units=>3},shift }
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
    assert_eq!(r.issues.len(), 1, "{:?}", r.issues);
    assert_eq!(r.issues[0].message, "set_sku is a read-only setter");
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
    assert_eq!(r.issues.len(), 1, "{:?}", r.issues);
    assert_eq!(r.issues[0].message, "unresolved method missing");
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
fn conditional_results_require_evidence() {
    let r = analyze(
        r#"
package DateTime;
sub month { 2 }
sub _month_length { my @a=(31,28); $a[$_[2]-1] }
sub compare { return undef unless defined $_[1]; 1 }
sub is_between { my ($v,$a,$b)=@_; $v->compare($a)>0 && $v->compare($b)<0 }
sub length_ok { $_[0]->_month_length(2024,$_[0]->month) }
sub unchecked_length { $_[0]->_month_length(2024,13) }
my $ok=DateTime->length_ok;
my $bad=DateTime->unchecked_length;
my $missing=DateTime->compare(undef);
DateTime->is_between(undef,undef);
"#,
    );
    inferred(&r, "$ok", "Int");
    inferred(&r, "$bad", "Int | Undef");
    inferred(&r, "$missing", "Int | Undef");
    assert_eq!(
        r.issues
            .iter()
            .filter(|d| d.message.contains("requires defined argument"))
            .count(),
        2,
        "{:?}",
        r.issues
    );
}
#[test]
fn perl_guards_respect_prototypes_and_context() {
    let r = analyze(
        r#"
use Scalar::Util qw(looks_like_number);
my $len="text";
my $n=looks_like_number $len && $len > 2 ? 1 : 0;
my @names=readdir($dh);
my $one=readdir($dh);
my $bad=$len+2;
"#,
    );
    inferred(&r, "@names", "Array<Str>");
    inferred(&r, "$one", "Str | Undef");
    assert_eq!(r.issues.len(), 1, "{:?}", r.issues);
    assert_eq!(r.issues[0].code, "TypeMismatch");
}

#[test]
fn numeric_requirements_follow_the_selected_tag_through_wrappers() {
    let r = analyze(
        r#"
sub check_arg { my ($key, $v) = @_; ($key eq 'qty' || $key eq 'price') and $v > 0 }
sub forward { my ($k,$v) = @_; check_arg($k,$v) }
forward('title','text');
forward('price',4);
forward('qty','wrong');
"#,
    );
    assert_eq!(r.issues.len(), 1, "{:?}", r.issues);
    assert_eq!(r.issues[0].code, "TypeMismatch");
    assert!(
        r.issues[0].message.contains("tag-selected value"),
        "{:?}",
        r.issues
    );
}

#[test]
fn next_method_uses_the_inherited_signature() {
    let r = analyze(
        "package Base; sub label { 1 } package X; use parent 'Base'; use mro 'c3'; sub label { my $v = shift; $v->next::method() } my $x = X->label;",
    );
    inferred(&r, "$x", "Int");
    assert!(r.issues.is_empty(), "{:?}", r.issues);
}

#[test]
fn recursive_list_widens_in_small_workspaces() {
    let r = analyze(
        r#"
package Node;
sub has_parent { 1 }
sub parent { return bless {}, 'Node' }
sub parents { my $self = shift; return unless $self->has_parent; return ($self->parent, $self->parent->parents) }
my @chain = Node->parents;
"#,
    );
    inferred(&r, "@chain", "Array<Unchecked>");
    let f = r
        .symbols
        .iter()
        .find(|s| s.name == "parents" && s.declaration)
        .unwrap();
    assert!(
        f.notation().contains("list ArrayRef<Unchecked>"),
        "{}",
        f.notation()
    );
    assert!(
        r.issues
            .iter()
            .all(|d| d.message.starts_with("recursive inference for ")),
        "{:?}",
        r.issues
    );
}

#[test]
fn opaque_ancestry_keeps_the_known_lookup_prefix() {
    let r = analyze(
        "package Root;sub hidden { 3 } package Parent;our @ISA=choose();sub public { 'ok' } package Child;use parent 'Parent';my $ok=Child->public;Child->hidden;",
    );
    inferred(&r, "$ok", "Str");
    assert!(
        r.issues
            .iter()
            .any(|d| d.message == "unresolved method hidden")
    );
}

#[test]
fn assignment_to_a_copy_preserves_the_callers_optional_number() {
    let r = analyze(
        r#"
sub reset { my $copy=shift; $copy=5 }
my $bytes = -s 'source';
reset($bytes);
my $next = $bytes + 1;
"#,
    );
    assert!(
        r.issues
            .iter()
            .any(|d| d.code == "TypeMismatch" && d.message.contains("Int | Undef")),
        "{:?}",
        r.issues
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
        r.issues.iter().any(|d| d.code == "TypeMismatch"),
        "{:?}",
        r.issues
    );
}

#[test]
fn open_arguments_and_shared_collections_are_not_permanently_empty() {
    let r = analyze(
        r#"
sub expand { my $name=shift; my @out=map { my $val=$_; $val } (my @rest=@_); return @out }
{
    my %cache;
    sub get { $cache{$_[0]} }
    sub put { $cache{$_[0]} = $_[1] }
}
put('a',42);
my $found=get('a') or die;
my $after=3;
"#,
    );
    inferred(&r, "$val", "Unchecked");
    inferred(&r, "$after", "Int");
}

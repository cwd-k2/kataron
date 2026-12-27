use kataron::{Report, Workspace};
fn analyze(s: &str) -> Report {
    let mut w = Workspace::default();
    w.insert("test.pl", s.into());
    w.analyze().remove("test.pl").unwrap()
}
fn inferred(r: &Report, name: &str, want: &str) {
    let s = r
        .symbols()
        .iter()
        .find(|s| s.name == name && s.declaration)
        .unwrap();
    assert_eq!(s.notation(), want, "{name}: {:?}", r.issues());
}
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
        r.issues()
            .iter()
            .filter(|d| d.message.contains("requires defined argument"))
            .count(),
        2,
        "{:?}",
        r.issues()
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
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].code, "TypeMismatch");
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
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].code, "TypeMismatch");
    assert!(
        r.issues()[0].message.contains("tag-selected value"),
        "{:?}",
        r.issues()
    );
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
        .symbols()
        .iter()
        .find(|s| s.name == "parents" && s.declaration)
        .unwrap();
    assert!(
        f.notation().contains("list Array<Unchecked>"),
        "{}",
        f.notation()
    );
    assert!(
        r.issues()
            .iter()
            .all(|d| d.message.starts_with("recursive inference for ")),
        "{:?}",
        r.issues()
    );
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
fn assignment_to_a_copy_preserves_the_callers_optional_number() {
    let r = analyze(
        r#"
sub reset { my $copy=shift; $copy=5 }
my $bytes = -s 'source';
main::reset($bytes);
my $next = $bytes + 1;
"#,
    );
    assert!(
        r.issues()
            .iter()
            .any(|d| d.code == "TypeMismatch" && d.message.contains("Int | Undef")),
        "{:?}",
        r.issues()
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

#[test]
fn blessed_payloads_specialize_per_call_and_across_getters() {
    let r = analyze(
        r#"
package Product;
sub new { my ($class, $sku, $price)=@_; bless {sku=>$sku,price=>$price},$class }
sub price { my $self=shift; my $n=$self->{price}; return $n }
sub sku { $_[0]->{sku} }
sub info { $_[0]->{sku} }
package main;
sub read_price { my $p=shift; $p->price }
my $a=Product->new("sku",42);
my $b=Product->new(1,"ask");
my $cheap=read_price($a);
my $quote=read_price($b);
my $label=$a->sku;
my $id=$b->info;
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for (name, t) in [
        ("$cheap", "Int"),
        ("$quote", "Str"),
        ("$label", "Str"),
        ("$id", "Int"),
    ] {
        inferred(&r, name, t)
    }
}

#[test]
fn wrappers_project_chains_callbacks_and_collections() {
    let r = analyze(
        r#"
use HTTP::Request::Common qw(GET);
sub size { my $input=shift; my $headers=$input->headers; return $headers->content_length }
sub wrap { my $r=shift; size($r) }
sub verb { shift->method }
sub invoke { my $cb=shift; my $got=$cb->(); $got->method }
sub first { $_[0]->{item}->{name} }
my $req=GET("x");
my $bytes=wrap($req);
my $name=verb($req);
my $kind=invoke(sub {GET("y")});
my $field=first({item=>{name=>"N"}});
my @items=($req,$req);
my $method=$items[0]->method;
my $absent=wrap("Unavailable");
"#,
    );
    inferred(&r, "$req", "Object<HTTP::Request>");
    inferred(&r, "$bytes", "Int | Undef");
    for name in ["$name", "$kind", "$field", "$method"] {
        inferred(&r, name, "Str")
    }
    inferred(&r, "$absent", "Unchecked");
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert!(
        r.issues()[0]
            .message
            .contains("headers/0 -> content_length/0")
    );
}

#[test]
fn reordered_arguments_preserve_generic_and_checked_member_types() {
    let r = analyze(
        r#"
use Kataron;
package Cart;
sub new { bless {}, shift }
sub echo { my ($self,$value)=@_; $value }
sub charge($self:Any,$value:Int):Int { $value }
package main;
sub relay { my ($obj,$value)=@_; $obj->echo($value) }
sub flip { my ($value,$obj)=@_; relay($obj,$value) }
sub check_price { my ($o,$x)=@_; $o->charge($x) }
my $a=flip(42,Cart->new);
my $b=flip("sku",Cart->new);
my $paid=check_price(Cart->new,100);
check_price(Cart->new,"oops");
"#,
    );
    inferred(&r, "$a", "Int");
    inferred(&r, "$b", "Str");
    inferred(&r, "$paid", "Int");
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].code, "TypeMismatch");
}

#[test]
fn unrelated_returns_overwrites_and_unknown_keys_are_not_projections() {
    let r = analyze(
        r#"
use HTTP::Request::Common qw(GET);
sub opt { my $v=shift; return 1 if rand; $v->method }
sub change { my $v=shift; my $x=$v->method; $x = shift; return $x }
sub lookup { my ($r,$k)=@_; $r->{$k} }
sub mutate { my $r=shift; $r->{value}=undef; return $r->{value} }
my $q=GET("x");
my $a=opt($q);
my $b=change($q, 'z');
my $c=lookup({name=>"N"},"name");
my $d=mutate({value=>1});
"#,
    );
    for name in ["$a", "$b", "$c", "$d"] {
        inferred(&r, name, "Unchecked")
    }
}

#[test]
fn scalar_and_list_method_exits_do_not_share_a_projection() {
    let r = analyze(
        r#"
use HTTP::Request::Common qw(GET);
sub response { if (wantarray) { return (1,2) } else { return GET("x") } }
my $req=response();
my $verb=$req->method;
my ($a,$b)=response();
"#,
    );
    inferred(&r, "$req", "Object<HTTP::Request>");
    inferred(&r, "$verb", "Str");
    inferred(&r, "$a", "Int");
    inferred(&r, "$b", "Int");
}

#[test]
fn named_constructors_and_literal_indices_are_call_specific() {
    let r = analyze(
        r#"
use v5.40;
package User;
sub new {my $class=shift; bless {@_}, $class}
sub score {shift->{score}}
sub label ($self) { $self->{label} }
sub head { shift->[0] }
package main;
sub read_score ($x) { $x->score }
my $user=User->new(score=>"old", label=>"U",score=>42);
my $n=read_score($user);
my $s=$user->label;
my $a=User::head([1,2]);
my $key=shift;
my $unknown=User->new($key=>10)->score;
"#,
    );
    inferred(&r, "$n", "Int");
    inferred(&r, "$s", "Str");
    inferred(&r, "$a", "Int | Undef");
    inferred(&r, "$unknown", "Unchecked");
}

#[test]
fn object_interfaces_do_not_grant_numeric_or_private_field_types() {
    let r = analyze(
        r#"
use HTTP::Request::Common qw(GET);
my $one=GET("x");
my $two=GET("y");
my $order=$one <=> $two;
my $opaque=$one->{private};
my $bad=$one + 1;
"#,
    );
    inferred(&r, "$opaque", "Unchecked");
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].code, "TypeMismatch");
}

#[test]
fn subscript_on_an_argument_is_not_the_argument_itself() {
    let r = analyze(
        r#"
sub read_name { $_[0]->{items}->[0] }
my $first=read_name({items=>["sku"]});
"#,
    );
    inferred(&r, "$first", "Str | Undef");
    assert!(
        r.symbols()
            .iter()
            .filter_map(|s| r.result_path_at(s.span.start))
            .any(|v| v == "arg 1 -> {items} -> [0]")
    );
}

#[test]
fn storing_a_context_sensitive_method_result_selects_scalar_context() {
    let r = analyze(
        r#"
package Cart;
sub new {bless {},shift}
sub prices { wantarray ? (1,2) : "total" }
package main;
sub price {my $cart=shift; my $total=$cart->prices; return $total}
my ($x)=price(Cart->new);
"#,
    );
    inferred(&r, "$x", "Str");
}

#[test]
fn opaque_object_storage_requires_evidence_but_bad_records_still_fail() {
    let r = analyze(
        r#"
use Kataron;
use HTTP::Request::Common qw(GET);
sub inspect($x: +{code: ArrayRef<Str>}): Int { 1 }
inspect(GET("x"));
inspect(+{code=>[1]});
"#,
    );
    let codes = r.issues().iter().map(|d| d.code).collect::<Vec<_>>();
    assert_eq!(codes, ["Unchecked", "TypeMismatch"], "{:?}", r.issues());
}

#[test]
fn optional_method_result_is_defined_only_after_a_nonempty_match() {
    let r = analyze(
        r#"
use Kataron;
sub decode($s: Str): Str { $s }
my $host=URI->new("https://example.test")->host;
if ($host =~ /(^|\.)xn--/) { decode($host) }
if ($host =~ /x*/) { decode($host) }
if ($host !~ /x+/) { decode($host) }
"#,
    );
    assert_eq!(r.issues().len(), 2, "{:?}", r.issues());
    assert!(r.issues().iter().all(|d| d.code == "TypeMismatch"));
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
fn reference_guards_are_local_and_do_not_invent_result_types() {
    let r = analyze(
        r#"
sub maybe { my $cb=shift; if (ref($cb) eq 'CODE') { my $unknown=$cb->(1); } }
maybe(1);
sub count_args { scalar @_ }
sub apply { my $cb=shift; $cb->(1,2) }
my $n=apply(\&count_args);
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    inferred(&r, "$unknown", "Unchecked");
    inferred(&r, "$n", "Int");
    let bad = analyze("sub apply { my $fn=shift; $fn->(2) } apply(sub ($x,$y) {1});");
    assert!(
        bad.issues().iter().any(|d| d.message.contains("CALL/1")),
        "{:?}",
        bad.issues()
    );
}

#[test]
fn positive_isa_tests_use_the_literal_value_and_expire() {
    let r = analyze(
        r#"
package Entry; sub price { 125 }
package Cart; use constant ITEM => 'Entry';
my $item = $opaque;
if ($item->isa(ITEM)) { my $a=$item->price; }
if ($item->isa('Entry')) { my $b=$item->price; $item=shift; my $changed=$item->price; }
my $outside=$item->price;
"#,
    );
    inferred(&r, "$a", "Int");
    inferred(&r, "$b", "Int");
    inferred(&r, "$changed", "Unchecked");
    inferred(&r, "$outside", "Unchecked");
    assert_eq!(
        r.issues()
            .iter()
            .filter(|d| d.message == "unresolved method price")
            .count(),
        2,
        "{:?}",
        r.issues()
    );
}

#[test]
fn callback_prefixes_belong_to_registered_positions_only() {
    let r = analyze(
        r#"
package Plack::Test::Suite;
our @TEST=(['price',sub { my $send=shift; my $reply=$send->(1); my $status=$reply->code; },
 sub { my $other=shift; my $unrelated=$other->(1); }]);
{ my @TEST=(['local',sub {my $cb=shift; my $lexical=$cb->(1);}]); }
package Elsewhere;
our @TEST=(['other',sub {my $cb=shift; my $foreign=$cb->(1);}]);
"#,
    );
    inferred(&r, "$reply", "Object<HTTP::Response>");
    inferred(&r, "$status", "Int");
    for name in ["$unrelated", "$lexical", "$foreign"] {
        inferred(&r, name, "Unchecked");
    }
}

#[test]
fn listener_prefix_keeps_the_actual_receiver_and_an_open_tail() {
    let r = analyze(
        r#"
package Stream; use parent 'Mojo::EventEmitter';
sub size { 23 }
Stream->on(data => sub { my ($stream,$data)=@_; my $size=$stream->size; });
package Override; use parent 'Stream'; sub on { 1 }
Override->on(data => sub { my $custom=shift; });
"#,
    );
    inferred(&r, "$stream", "Object<Stream>");
    inferred(&r, "$size", "Int");
    inferred(&r, "$data", "Unchecked");
    inferred(&r, "$custom", "Unchecked");
}

#[test]
fn guarded_optional_fields_require_the_same_owner_and_no_intervening_store() {
    let r = analyze(
        r#"
package Test2::Hub;
sub guard {
    my $self=shift;
    if ($self->{_formatter}) {
       my $first=$self->{_formatter};
       $self->{_formatter}=undef;
       my $after=$self->{_formatter};
    }
    my $unguarded=$self->{_formatter};
}
"#,
    );
    inferred(&r, "$first", "Object<Test2::Formatter>");
    inferred(&r, "$after", "Unchecked");
    inferred(&r, "$unguarded", "Unchecked");
}

#[test]
fn imported_factory_and_qualified_factory_agree() {
    let r = analyze(
        r#"
use Test2::API qw(test2_stack);
my $short=test2_stack->top;
my $full=Test2::API::test2_stack->top;
package Local; sub price { 12 }
sub pick { my $self=shift; my $class=shift; my $dynamic=$class->price; }
"#,
    );
    inferred(&r, "$short", "Object<Test2::Hub>");
    inferred(&r, "$full", "Object<Test2::Hub>");
    inferred(&r, "$dynamic", "Unchecked");
}

#[test]
fn only_all_digit_method_exits_support_numeric_nonempty_text() {
    let r = analyze(
        r#"
package Parser;
sub port { my $s=shift; return $1 if $s =~ /:(\d*)$/; return; }
sub mixed { my $s=shift; return $1 if $s =~ /:(\d*)$/; return 'auto'; }
my $port=Parser->port;
my $mixed=Parser->mixed;
my $ok=defined($port) && ($port eq '' || $port == 80);
my $bad=$mixed ne '' && $mixed == 80;
"#,
    );
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].code, "TypeMismatch");
}

#[test]
fn a_guarded_backing_field_flows_through_a_getter_only_on_the_proven_edge() {
    let r = analyze(
        r#"
package Type::Coercion;
sub parameterized_from { $_[0]{parameterized_from} }
sub is_parameterized { exists $_[0]{parameters} }
sub inspect {
    my $self=shift;
    my $before=$self->parameterized_from;
    return unless $self->is_parameterized;
    my $parent=$self->parameterized_from;
    $self->{parameterized_from}=undef;
    my $cleared=$self->parameterized_from;
}
"#,
    );
    inferred(&r, "$before", "Unchecked");
    inferred(&r, "$parent", "Object<Type::Coercion>");
    inferred(&r, "$cleared", "Unchecked");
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

#[test]
fn version_fallback_respects_local_implementations_and_required_versions() {
    let r = analyze(
        r#"
package Local;
sub VERSION { 123 }
package main;
my $own=Local->VERSION;
my $maybe=Remote->VERSION;
my $checked=Remote->VERSION(1.23);
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    inferred(&r, "$own", "Int");
    inferred(&r, "$maybe", "Str | Undef");
    inferred(&r, "$checked", "Str");
}

#[test]
fn version_comparisons_do_not_make_strings_numeric() {
    let r = analyze(
        r#"
package Local;
sub VERSION { 'unknown' }
package main;
my $guard=Remote->VERSION >= 1.2;
my $bad=Remote->VERSION + 1;
my $custom=Local->VERSION >= 1.2;
"#,
    );
    inferred(&r, "$guard", "Bool");
    assert_eq!(r.issues().len(), 2, "{:?}", r.issues());
    assert!(r.issues().iter().all(|i| i.code == "TypeMismatch"));
}

#[test]
fn record_arithmetic_specializes_each_plain_call() {
    let r = analyze(
        r#"
        sub total { my $r=shift; my $alias=$r; my $p=$alias->{cents}; $p * ($alias->{units} // 1) }
        sub units { my ($r)=@_; $r->{units} // 1 }
        sub half { $_[0]->{cents} / 2 }
        my $o = {cents=>4}; my $copy = $o;
        my $a = total($copy);
        my $b = total({cents=>4, units=>1.5});
        my $c = total({cents=>4, units=>undef});
        my $d = units($o);
        my $e = units({units=>'some'});
        my $f = half($o);
        my $g = total({cents=>'003'});
        my $h = total({cents=>4,units=>0});
        my $digits = '003';
        my $j = total({cents=>$digits});
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for (name, ty) in [
        ("$a", "Int"),
        ("$b", "Num"),
        ("$c", "Int"),
        ("$d", "Int"),
        ("$e", "Str"),
        ("$f", "Num"),
        ("$g", "Num"),
        ("$h", "Int"),
        ("$j", "Num"),
    ] {
        inferred(&r, name, ty);
    }
}

#[test]
fn plain_record_errors_reach_calls_without_rewriting_the_callee() {
    for body in [
        "my $x=shift; $x->{cost}*2",
        "my ($x)=@_; $x->{cost}*2",
        "$_[0]->{cost}*2",
        "my $r=shift; my $x=$r->{cost}; return $x*2",
    ] {
        let r = analyze(&format!(
            "sub price {{ {body} }}
          price({{wrong=>1}}); price({{cost=>undef}}); price({{cost=>'bad'}});
          my $ok = price({{cost=>2}});"
        ));
        let codes: Vec<_> = r.issues().iter().map(|d| d.code).collect();
        assert_eq!(
            codes,
            ["MissingField", "TypeMismatch", "TypeMismatch"],
            "{body}: {:?}",
            r.issues()
        );
        assert!(r.issues().iter().all(|d| d.message.contains("cost")));
        inferred(&r, "$ok", "Int");
    }
}

#[test]
fn readonly_record_call_does_not_relax_shared_writable_storage() {
    let pre = r#"
        use Kataron;
        def Order: Type = +{ cents: Int, units?: Int };
        my $full = {cents=>4, units=>2};
        my $short = {cents=>4};
        my $copy = $short;
    "#;
    let r = analyze(&format!(
        "{pre}
        sub total[Pure]($o: Order): Int {{ $o->{{cents}} * ($o->{{units}} // 1) }}
        total($full); total($short); total($copy);
        my $bad={{cents=>4, units=>'bad'}}; total($bad);"
    ));
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].code, "TypeMismatch");
    for (result, body) in [
        ("Int", "$o->{units}=1; $o->{cents}"),
        ("Int", "my $a=$o; $a->{units}=1; $o->{cents}"),
        ("Order", "$o"),
    ] {
        let r = analyze(&format!(
            "{pre} sub action($o: Order): {result} {{ {body} }} action($full);"
        ));
        assert!(
            r.issues()
                .iter()
                .any(|d| d.code == "TypeMismatch" && d.message.contains("argument 1 of action")),
            "{body}: {:?}",
            r.issues()
        );
    }
}

#[test]
fn record_reads_respect_rebinding_writes_and_hidden_fields() {
    let r = analyze(
        r#"
        sub total { my $r=shift; $r->{price} * 2 }
        sub update { my $r=shift; $r->{price}=2.5 }
        my $o = {price=>5}; my $a = $o;
        $a = {price=>2.5};
        my $old = total($o);
        my $new = total($a);
        my $s = $o;
        update($s);
        my $later = total($o);
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    inferred(&r, "$old", "Int");
    inferred(&r, "$new", "Num");
    inferred(&r, "$later", "Num");
    let r = analyze(
        r#"
        use Kataron;
        sub read_units($o: +{ cents: Int, units?: Int }): Int { $o->{units} // 1 }
        sub hidden($o: +{ cents: Int }): Int { read_units($o) }
    "#,
    );
    assert!(
        r.issues()
            .iter()
            .any(|d| d.code == "Unchecked" && d.message.contains("read_units")),
        "{:?}",
        r.issues()
    );
}

#[test]
fn record_key_arguments_are_resolved_per_call() {
    let r = analyze(
        r#"
        sub twice { my ($r, $key)=@_; $r->{$key} * 2 }
        my $o = {cents=>4, rate=>1.5, label=>'bad'};
        my $a = twice($o, "cents");
        my $b = twice($o, 'rate');
        twice($o, 'label');
        twice($o, 'missing');
        my $c = twice($o, lc "CENTS");
    "#,
    );
    let codes: Vec<_> = r.issues().iter().map(|d| d.code).collect();
    assert_eq!(codes, ["TypeMismatch", "MissingField"], "{:?}", r.issues());
    inferred(&r, "$a", "Int");
    inferred(&r, "$b", "Num");
    inferred(&r, "$c", "Num");
}

#[path = "dispatch/guarded_reads.rs"]
mod guarded_reads;

use super::{analyze, inferred};

#[test]
fn recursive_list_widens_in_small_workspaces() {
    let r = analyze(
        r#"
package Node;
sub has_parent { 1 }
sub parent { return bless +{}, 'Node' }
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
sub new { my ($class, $sku, $price)=@_; bless +{sku=>$sku,price=>$price},$class }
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
my $field=first(+{item=>+{name=>"N"}});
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
sub new { bless +{}, shift }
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
my $c=lookup(+{name=>"N"},"name");
my $d=mutate(+{value=>1});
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
sub new {my $class=shift; bless +{@_}, $class}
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
fn subscript_on_an_argument_is_not_the_argument_itself() {
    let r = analyze(
        r#"
sub read_name { $_[0]->{items}->[0] }
my $first=read_name(+{items=>["sku"]});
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
sub new {bless +{},shift}
sub prices { wantarray ? (1,2) : "total" }
package main;
sub price {my $cart=shift; my $total=$cart->prices; return $total}
my ($x)=price(Cart->new);
"#,
    );
    inferred(&r, "$x", "Str");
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

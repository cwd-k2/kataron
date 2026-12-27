use super::{analyze, inferred};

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

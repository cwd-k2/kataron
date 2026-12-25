use kataron::{Report, Workspace};
fn check(src: &str) -> Report {
    let mut w = Workspace::default();
    w.insert("app.pl", format!("use Kataron;\n{src}"));
    w.analyze().remove("app.pl").unwrap()
}
fn inferred(r: &Report, name: &str, expected: &str) {
    let s = r
        .symbols
        .iter()
        .find(|s| s.declaration && s.name == name)
        .unwrap();
    assert_eq!(s.notation(), expected, "{name}");
}
#[test]
fn receiver_follows_factory_inheritance_and_self_returns() {
    let r = check(
        r#"
package Base;
sub new { bless {price=>10},shift }
sub same { $_[0] }
sub price { 10 }
sub via_shift { shift->price }
sub via_index { $_[0]->price }
package Shop;
use parent 'Base';
sub code { "abc" }
sub build { Shop->new }
package main;
my $sku = Shop::build()->same->code;
my $v = Shop->new->via_shift;
my $w = Shop->new->via_index;
"#,
    );
    assert!(r.issues.is_empty(), "{:?}", r.issues);
    inferred(&r, "$sku", "Str");
    inferred(&r, "$v", "Int");
    inferred(&r, "$w", "Int");
}
#[test]
fn mutated_argument_list_is_not_the_receiver() {
    for setup in ["shift;", "$_[0]='Other';", "pop @_;", "@_ = ('Other');"] {
        let r = check(&format!(
            "package Base; sub price {{10}} sub unknown {{ {setup} $_[0]->price }}"
        ));
        assert!(
            r.issues
                .iter()
                .any(|d| d.message == "unresolved method price"),
            "{setup}: {:?}",
            r.issues
        );
    }
}
#[test]
fn callback_first_gets_later_arguments_and_effect_row() {
    let r = check(
        r#"
sub run<A: Type,B: Type,E: Effect>[E]($f: [E](A) -> B, $x: A): B { $f->($x) }
my $n=run(sub ($v) { $v + 1 }, 2);
sub noisy[Pure](): Int { run(sub ($x) {say $x; $x}, 1) }
my $bad=run(sub ($v) { $v + 1 }, 'abc');
"#,
    );
    inferred(&r, "$n", "Int");
    inferred(&r, "$v", "Int");
    for kind in ["EffectMismatch", "TypeMismatch"] {
        assert!(r.issues.iter().any(|d| d.code == kind), "{:?}", r.issues);
    }
    assert!(
        !r.issues.iter().any(|d| d.code == "Unchecked"),
        "{:?}",
        r.issues
    );
}
#[test]
fn callback_creation_is_not_invocation() {
    let r = check(
        r#"
sub run($f: () -> Int): Int { $f->() }
my $n=2;
my $change=sub { $n="changed"; 1 };
my $ok: Int=$n;
$change->();
my $bad: Int=$n;
my $x=4;
run(sub { $x='changed'; 0 });
my $bad2: Int=$x;
"#,
    );
    assert_eq!(r.issues.len(), 2, "{:?}", r.issues);
    assert!(
        r.issues
            .iter()
            .all(|d| d.code == "TypeMismatch" && d.message.contains("Int | Str"))
    );
    inferred(&r, "$change", "[State](...) -> Int");
}
#[test]
fn decimal_literals_do_not_round_into_integer_proofs() {
    let r = check(
        "my $a=3.00; my $b=100e-2; my $c=1.00000000000000001; my $d=1/2; my $e=0xDEAD; my $f=2.5e1; my $g: Int='123'; my $h: Int=2.5;",
    );
    for s in ["$a", "$b", "$e", "$f"] {
        inferred(&r, s, "Int")
    }
    for s in ["$c", "$d"] {
        inferred(&r, s, "Num")
    }
    assert_eq!(r.issues.len(), 2, "{:?}", r.issues);
}
#[test]
fn lower_and_upper_bounds_are_lexical_and_expire_on_resize() {
    for (guard, edit, ok) in [
        ("$i >= 0 && $i < @$xs", "", true),
        ("@$xs > $i && 0 <= $i", "", true),
        ("$i >= 0 && $i < @$xs && $i < @$ys", "", true),
        ("$i < @$xs", "", false),
        ("$i >= 0 && $i <= @$xs", "", false),
        ("$i >= 0 && $i < @$ys", "", false),
        ("$i >= 0 && $i < @$xs", "$i=300;", false),
        ("$i >= 0 && $i < @$xs", "my $copy=$xs; pop @$copy;", false),
    ] {
        let r = check(&format!(
            "sub at($xs:ArrayRef<Int>, $ys:ArrayRef<Int>, $i:Int): Int {{ die unless {guard}; {edit} return $xs->[$i]; }}"
        ));
        assert_eq!(r.issues.is_empty(), ok, "{guard} {edit}: {:?}", r.issues);
        if !ok {
            assert!(r.issues.iter().any(|d| d.code == "TypeMismatch"))
        }
    }
}
#[test]
fn nonempty_for_initializes_but_empty_and_skipped_do_not() {
    for (list, skip, ok) in [
        ("(1,2)", "", true),
        ("()", "", false),
        ("(1,2)", "next if $v;", false),
    ] {
        let r = check(&format!(
            "my @a={list}; my $last; for my $v (@a) {{ {skip} $last=$v; }} my $n:Int=$last;"
        ));
        assert_eq!(r.issues.is_empty(), ok, "{list} {skip}: {:?}", r.issues);
    }
}
#[test]
fn byte_count_is_optional_and_buffer_is_written() {
    let r = check("my $buf=''; my $n=read(STDIN,$buf,4); my $b:Int=3; sysread(STDIN,$b,4);");
    inferred(&r, "$n", "Int | Undef");
    assert_eq!(r.issues.len(), 1, "{:?}", r.issues);
    assert_eq!(r.issues[0].code, "TypeMismatch");
}
#[test]
fn fluent_attributes_require_a_literal_provider_and_respect_overrides() {
    let r = check(
        r#"
package Record;
use Mojo::Base -base;
has 'name';
has [qw(sku title)];
sub new { bless {sku=>12}, shift }
sub price { 12 }
package Child;
use Mojo::Base 'Record', -signatures;
sub title { 'override' }
package main;
my $id=Child->new->sku;
my $value=Child->new->name("hat")->price;
my $title=Child->new->title;
"#,
    );
    assert!(r.issues.is_empty(), "{:?}", r.issues);
    inferred(&r, "$id", "Int");
    inferred(&r, "$value", "Int");
    inferred(&r, "$title", "Str");
    for flags in ["-strict", "$base", "'One','Two'"] {
        let r = check(&format!(
            "package Shop;use Mojo::Base {flags};has 'qty'; Shop->qty;"
        ));
        assert!(
            r.issues
                .iter()
                .any(|d| d.message == "unresolved method qty"),
            "{flags}: {:?}",
            r.issues
        );
    }
}

#[test]
fn hash_membership_and_definedness_follow_both_bindings() {
    for (element, guard, edit, ok) in [
        ("Int", "exists $h->{$k}", "", true),
        ("Int | Undef", "exists $h->{$k}", "", false),
        ("Int | Undef", "defined $h->{$k}", "", true),
        ("Int | Undef", "$h->{$k}", "", true),
        ("Int", "exists $h->{$k}", "$k='other';", false),
        (
            "Int",
            "defined $h->{$k}",
            "my $a=$h;delete $a->{$k};",
            false,
        ),
        ("Int", "defined $h->{other}", "", false),
    ] {
        let r = check(&format!(
            "sub fetch($h: HashRef<{element}>, $k: Str): Int {{die unless {guard};{edit} return $h->{{$k}};}}"
        ));
        assert_eq!(r.issues.is_empty(), ok, "{guard} {edit} {:?}", r.issues);
    }
}

#[test]
fn nested_field_rename_preserves_other_owners() {
    let mut w = Workspace::default();
    let src = r#"use Kataron;
def Sale: Type = +{id: Int, item: +{id: Str}};
sub read_id($sale: Sale): Str { $sale->{item}{id} }
my $sale: Sale=+{id=>1,item=>+{id=>'sku'}};
my $id=$sale->{id};
"#;
    w.insert("a.pl", src.into());
    let reports = w.analyze();
    assert!(
        reports["a.pl"].issues.is_empty(),
        "{:?}",
        reports["a.pl"].issues
    );
    for (site, expected) in [
        ("id: Str", ["id: Str", "id=>'sku'", "id} }"]),
        ("id: Int", ["id: Int", "id=>1", "id};"]),
    ] {
        let g = w
            .field_group(&reports, "a.pl", src.find(site).unwrap())
            .unwrap();
        assert_eq!(g.sites.len(), 3);
        for text in expected {
            assert!(
                g.sites
                    .iter()
                    .any(|v| v.location.span.start == src.find(text).unwrap()),
                "{text}"
            );
        }
    }
}

#[test]
fn checkout_persisted_values_and_request_fields_are_checked() {
    for (path, old, bad, code) in [
        (
            "Orders.pm",
            "$quote->{total}",
            "$quote->{totla}",
            "UnknownField",
        ),
        ("Orders.pm", "$quote->{total}", "'free'", "TypeMismatch"),
        (
            "orders.pl",
            "$receipt->{status}",
            "$receipt->{result}",
            "UnknownField",
        ),
        (
            "orders.pl",
            "$sku, $qty, $method",
            "$sku, $sku, $method",
            "TypeMismatch",
        ),
    ] {
        let mut w = Workspace::default();
        for (name, text) in [
            (
                "Pricing.pm",
                include_str!("../example/checkout/lib/Pricing.pm"),
            ),
            (
                "Orders.pm",
                include_str!("../example/checkout/lib/Orders.pm"),
            ),
            ("orders.pl", include_str!("../example/checkout/orders.pl")),
        ] {
            w.insert(
                name,
                if path == name {
                    text.replace(old, bad)
                } else {
                    text.into()
                },
            );
        }
        let reports = w.analyze();
        assert!(
            reports[path].issues.iter().any(|d| d.code == code),
            "{bad}: {:?}",
            reports[path].issues
        );
    }
}

#[test]
fn companion_initialization_is_one_way_and_expires() {
    for (edit, ok) in [("", true), ("$flag=1;", false), ("$value=undef;", false)] {
        let r = check(&format!(
            "sub read_it($ok:Bool, $input: Int | Undef): Int {{my $flag; my $value; if ($ok) {{ $flag=$input; $value=1; }} {edit} die unless defined $flag; return $value;}}"
        ));
        assert_eq!(r.issues.is_empty(), ok, "{edit}: {:?}", r.issues);
    }
}
#[test]
fn unknown_callback_write_cannot_hide_an_uninitialized_path() {
    let r = check("my $v; external(sub { $v=unknown() }); my $n:Int=$v;");
    assert!(
        r.issues
            .iter()
            .any(|d| d.code == "TypeMismatch" && d.message.contains("Undef")),
        "{:?}",
        r.issues
    );
}

#[test]
fn explicit_scalar_and_rebound_self_do_not_dispatch_as_local_class() {
    for code in [
        "sub f($self:Str){$self->price}",
        "sub f {my $self=shift; $self='Other'; $self->price}",
    ] {
        let r = check(&format!("package Store;sub price {{42}} {code}"));
        assert!(
            r.issues
                .iter()
                .any(|d| d.message == "unresolved method price"),
            "{:?}",
            r.issues
        );
    }
}

#[test]
fn normalized_constructor_keeps_the_invocant_through_mutations() {
    for normalize in ["$cls=ref($cls) || $cls;", "$cls=ref($cls) if ref($cls);"] {
        let r = check(&format!(
            r#"package Order;
sub id {{ 1 }}
sub new {{ my $cls=shift; {normalize} my $order={{}}; bless $order,$cls; $order->{{sku}}='MUG'; $order->id; return $order; }}
my $id=Order->new->id;"#
        ));
        assert!(r.issues.is_empty(), "{normalize} {:?}", r.issues);
        inferred(&r, "$id", "Int");
    }
}

#[test]
fn callback_array_writes_join_elements_before_iteration() {
    let r = check(
        "my @values; my $save=sub { @values=(1,2); }; $save->(); for my $n (@values) { my $next=$n+1; }",
    );
    assert!(r.issues.is_empty(), "{:?}", r.issues);
    inferred(&r, "$n", "Int");
}

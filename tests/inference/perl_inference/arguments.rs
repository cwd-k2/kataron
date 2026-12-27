use super::check;
use kataron::{Workspace, rules::Rules};

#[test]
fn object_storage_dispatch_and_super_survive_unrelated_typed_rules() {
    let mut w = Workspace::default();
    w.set_rules(
        Rules::parse([include_bytes!("../../../example/extension/kataron.rules.json").as_slice()])
            .unwrap(),
    );
    for parent in [
        "use parent 'Base'",
        "use base qw(Base)",
        "our @ISA = qw(Base)",
    ] {
        let source = r#"
package Base;
sub new {my $class=shift; bless +{x=>1},$class}
sub name($self: Any, $x: Int): Str { "abc" }
package Leaf;
PARENT;
sub code {my $self=shift; $self->SUPER::name(3)}
package main;
my $obj=Leaf->new;
my $n=$obj->name(3);
my $x=$obj->{x};
my $bad=$obj->name('wrong');
"#
        .replace("PARENT", parent);
        w.insert("test", source);
        let r = w.analyze().remove("test").unwrap();
        assert_eq!(r.issues().len(), 1, "{parent} {:?}", r.issues());
        assert_eq!(r.issues()[0].code, "TypeMismatch");
        for (key, ty) in [("$x", "Int"), ("$n", "Str"), ("code", "[Pure](Any) -> Str")] {
            assert!(
                r.symbols()
                    .iter()
                    .any(|s| s.declaration && s.name == key && s.notation() == ty),
                "{key} {:?}",
                r.symbols()
            );
        }
    }
}

#[test]
fn dynamic_and_overwritten_classes_do_not_inherit_by_shape() {
    for body in [
        "my $class=shift; $class='Other'; bless +{},$class",
        "my $arg=shift; bless +{},shift",
        "+{}",
    ] {
        let r = check(&format!(
            "package A; sub new {{ {body} }} sub label {{ 1 }} package main; my $o=A->new; my $x=$o->label();"
        ));
        assert!(
            r.issues()
                .iter()
                .any(|d| d.code == "Unchecked" && d.message.contains("method label")),
            "{body} {:?}",
            r.issues()
        );
    }
}

#[test]
fn argument_consumption_is_independent_of_perl_spelling() {
    for shift in [
        "shift",
        "shift()",
        "shift ()",
        "shift @_",
        "shift  @_",
        "shift(@_)",
        "(shift @_)",
        "CORE::shift(@_)",
    ] {
        let report = check(&format!(
            r#"sub plus_one {{ my $x = {shift}; return $x + 1; }}
my $n = plus_one("abc");"#
        ));
        assert!(
            report.issues().iter().any(|d| d.code == "TypeMismatch"),
            "{shift}: {:?}",
            report.issues()
        );
        assert!(
            report
                .symbols()
                .iter()
                .any(|s| s.name == "$x" && s.declaration && s.notation() == "Num"),
            "{shift}"
        );
    }
    for other in ["shift @ARGV", "shift(@other)", "Other::shift(@_)"] {
        let report = check(&format!("sub f {{ my $x = {other}; return $x + 1 }}"));
        assert!(
            !report
                .symbols()
                .iter()
                .any(|s| s.name == "f" && s.notation().contains("(Num)")),
            "{other}"
        );
    }
}

#[test]
fn argument_sources_also_drive_constructor_and_polymorphic_results() {
    for shift in ["shift", "shift  @_", "shift(@_)", "CORE::shift(@_)"] {
        let r = check(&format!(
            r#"
package Order;
sub new {{ my $class = {shift}; bless +{{@_}}, $class }}
package main;
my $order=Order->new(cost=>42);
my $cost=$order->{{cost}};
sub mirror {{ my ($left,$right) = ({shift}, @_); return $right }}
my $label=mirror(1,"ok");
"#
        ));
        for (name, expected) in [("$cost", "Int"), ("$label", "Str")] {
            assert!(
                r.symbols()
                    .iter()
                    .any(|s| s.declaration && s.name == name && s.notation() == expected),
                "{shift}: {name} {:?}",
                r.issues()
            );
        }
    }
}

#[test]
fn alternatives_inherit_list_context_before_joining_slots() {
    let r = check(
        r#"
        my ($name,$version,$label)=@ARGV ? ('one',500,'x') : ('two',42,'y');
        my $n: Int=$version;
        my $s: Str=$label;
        my $one: Str=@ARGV ? (1,'x') : (2,'y');
        my ($ref,$k)=@ARGV ? ([1],2) : ([3],4);
        my $last: Int=$k;
        sub pair($key: Str,$v: Int): Int {$v}
        my $a=pair(@ARGV ? ('a', 1) : ('b', 2));
        my ($h,$v)=@ARGV ? (@ARGV ? ('a', 2) : ('b', 3)) : ('c', 4);
        my $count: Int=$v;
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for (var, ty) in [
        ("$version", "Int"),
        ("$label", "Str"),
        ("$k", "Int"),
        ("$a", "Int"),
        ("$v", "Int"),
    ] {
        assert_eq!(
            r.symbols()
                .iter()
                .find(|s| s.declaration && s.name == var)
                .unwrap()
                .notation(),
            ty
        );
    }
    let r = check("my ($x,$y)=@ARGV ? ('a',1) : ('b','bad'); my $i: Int=$y;");
    assert!(r.issues().iter().any(|i| i.code == "TypeMismatch"));
    let r = check("sub pair($x: Str,$y: Int): Int {$y} pair(@ARGV ? ('a',1) : ('b'));");
    assert!(
        r.issues()
            .iter()
            .any(|i| i.code == "Unchecked" && i.message.contains("expansion")),
        "{:?}",
        r.issues()
    );
}

#[test]
fn an_expanded_return_list_is_never_an_array_reference() {
    let report = check(
        r#"
        sub mixed {my @words=map {$_} @ARGV; return (@words,42)}
        my ($first,$next)=mixed();
        my $last: Int=mixed();
        sub count { return ('prefix',@ARGV) }
        my $n: Int=count();
        sub boxed { return [@ARGV] }
        my ($single)=boxed();
        my $v: ArrayRef<Str> = $single;
    "#,
    );
    assert!(report.issues().is_empty(), "{:?}", report.issues());
    for name in ["$first", "$next"] {
        let t = report
            .symbols()
            .iter()
            .find(|s| s.name == name && s.declaration)
            .unwrap();
        assert_eq!(t.notation(), "Int | Str | Undef");
    }
    let report =
        check("sub mixed {return (@ARGV,42)} my ($a)=mixed(); my $wrong: ArrayRef<Str>=$a;");
    assert!(report.issues().iter().any(|d| d.code == "TypeMismatch"));
}

#[test]
fn list_slots_follow_argument_cardinality_without_retyping_the_scalar_result() {
    let r = check(
        r#"
        sub collect {
            my ($head,%p)=@_;
            my @keys=map {$_ || shift @ARGV} @{$p{items} || []};
            my @out=@ARGV;
            @out=('only') if $head;
            return ('start',@keys,\@out,42);
        }
        my ($prefix,$empty,$last)=collect(1);
        my (undef,undef,$one,$n)=collect(2,items=>[undef]);
        my (undef,undef,undef,$pair,$k)=collect(3,items=>[],items=>['a','b']);
        my $i: Int=collect(1,items=>[1,2,3]);
        sub tail {my ($id,@args)=@_;return (@args,'end')}
        my ($zero)=tail(42);
        my (undef,undef,$two)=tail(42,1,2);
        sub project {my ($xs)=@_;my @out=map {$_} @$xs;return (@out,3)}
        my (undef,$result)=project([1]);
        sub named {my $head=shift;my %p=@_;my @out=map {$_ ? 1 : 0} @{$p{items}//[]};return (@out,'done')}
        my (undef,$done)=named('id',items=>[0]);
        sub passthrough {my @words=@_;return (@words,10)}
        my (undef,$last_slot)=passthrough('x');
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for (name, want) in [
        ("$prefix", "Str"),
        ("$empty", "ArrayRef<Str>"),
        ("$one", "ArrayRef<Str>"),
        ("$pair", "ArrayRef<Str>"),
        ("$last", "Int"),
        ("$n", "Int"),
        ("$k", "Int"),
        ("$zero", "Str"),
        ("$two", "Str"),
        ("$result", "Int"),
        ("$done", "Str"),
        ("$last_slot", "Int"),
    ] {
        let got = r
            .symbols()
            .iter()
            .find(|s| s.name == name && s.declaration)
            .unwrap();
        assert_eq!(got.notation(), want, "{name}");
    }
    let bad = check(
        "sub f {my ($x,@values)=@_;return (@values,42)} my (undef,$t)=f(1,'a'); my $bad: Str=$t;",
    );
    assert!(bad.issues().iter().any(|i| i.code == "TypeMismatch"));
}

#[test]
fn list_width_distinguishes_truth_from_definedness_and_missing_options() {
    let report = check(
        r#"
        sub prefix {my ($flag)=@_;my @v=$flag ? ('x','y') : ();return (@v,42)}
        sub opts {my (%p)=@_;my @v=defined($p{key}) ? ('x') : ();return (@v,42)}
        my ($zero)=prefix('0');
        my (undef,undef,$yes)=prefix(1);
        my (undef,$defined)=opts(key=>0);
        my (undef,$empty)=opts(key=>'');
        my ($missing)=opts();
        my ($undef)=opts(key=>undef);
        my ($unknown)=prefix($ARGV[0]);
        my ($wrong)=prefix(1); my $bad: Int=$wrong;
    "#,
    );
    for name in ["$zero", "$yes", "$defined", "$empty", "$missing", "$undef"] {
        let item = report
            .symbols()
            .iter()
            .find(|s| s.declaration && s.name == name)
            .unwrap();
        assert_eq!(item.notation(), "Int", "{name}");
    }
    assert!(
        report
            .symbols()
            .iter()
            .any(|s| s.declaration && s.name == "$unknown" && s.notation() == "Int | Str | Undef")
    );
    assert_eq!(
        report
            .issues()
            .iter()
            .filter(|d| d.code == "TypeMismatch")
            .count(),
        1,
        "{:?}",
        report.issues()
    );
}

#[test]
fn ordered_segments_preserve_each_actual_value_across_relays() {
    let r = check(
        r#"
    sub combine {
        my ($flag,@rest)=@_;
        my @extra=$flag ? ('enabled') : ();
        return ('start',@extra,12,@rest,'done')
    }
    sub pass {return combine(@_)}
    sub relay {pass(@_)}
    my (undef,$b,$c,$d,$e,$f)=relay(1,2,'tag');
    my (undef,$v,$w,$x,$y)=combine(0,'item',8);
    sub mirror {my @x=@_; return (@x,42,@x)}
    my ($left,$middle,$right)=mirror('key');
    sub text {my @x=@_;my @s=map {'str'} @x;return (@s,42)}
    my ($mapped)=text(1);
    sub values_of {my @x=@_;return @x}
    my ($one,$two)=values_of(1,'a');
    my $size=values_of(1,'a');
    sub conditional {
        my ($flag,@rest)=@_;
        my @pair=$flag ? ('key',1) : (2,'number');
        my @opt=defined($flag) ? ('defined',2) : ();
        my @mapped=map { 3 } @opt;
        return (@pair,@opt,@mapped,@rest)
    }
    my ($k,$n,$def,$d1,$m1,$m2,$tail)=conditional(1,'end');
    my ($z,$txt,$zero)=conditional(0);
    my (undef,undef,$last)=conditional(undef,4);
    my $bad: Int=$e;
    "#,
    );
    for (var, ty) in [
        ("$b", "Str"),
        ("$c", "Int"),
        ("$d", "Int"),
        ("$e", "Str"),
        ("$f", "Str"),
        ("$v", "Int"),
        ("$w", "Str"),
        ("$x", "Int"),
        ("$y", "Str"),
        ("$left", "Str"),
        ("$middle", "Int"),
        ("$right", "Str"),
        ("$mapped", "Str"),
        ("$one", "Int"),
        ("$two", "Str"),
        ("$size", "Int"),
        ("$k", "Str"),
        ("$n", "Int"),
        ("$def", "Str"),
        ("$d1", "Int"),
        ("$m1", "Int"),
        ("$m2", "Int"),
        ("$tail", "Str"),
        ("$z", "Int"),
        ("$txt", "Str"),
        ("$zero", "Str"),
        ("$last", "Int"),
    ] {
        let value = r
            .symbols()
            .iter()
            .find(|s| s.name == var && s.declaration)
            .unwrap();
        assert_eq!(value.notation(), ty, "{var}");
    }
    assert_eq!(
        r.issues()
            .iter()
            .filter(|d| d.code == "TypeMismatch")
            .count(),
        1
    );
}

#[test]
fn unresolved_spreads_and_non_identity_relays_do_not_supply_exact_positions() {
    for expr in ["f(missing())", "f(@ARGV)", "shuffle(1)"] {
        let r = check(&format!(
            "sub f {{my @x=@_;return (@x,42)}} sub shuffle {{shift; f(@_)}} my ($x,$y)={expr};"
        ));
        assert!(
            !r.symbols()
                .iter()
                .any(|s| s.declaration && s.name == "$y" && s.notation() == "Int"),
            "{expr}"
        );
    }
}

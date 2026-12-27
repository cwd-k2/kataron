use kataron::{Workspace, rules::Rules};

fn check(source: &str) -> kataron::Report {
    let mut w = Workspace::default();
    w.insert("test", source.into());
    w.analyze().remove("test").unwrap()
}

#[test]
fn object_storage_dispatch_and_super_survive_unrelated_typed_rules() {
    let mut w = Workspace::default();
    w.set_rules(
        Rules::parse([include_bytes!("../example/extension/kataron.rules.json").as_slice()])
            .unwrap(),
    );
    for parent in [
        "use parent 'Base'",
        "use base qw(Base)",
        "our @ISA = qw(Base)",
    ] {
        let source = r#"
package Base;
sub new {my $class=shift; bless {x=>1},$class}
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
        "my $class=shift; $class='Other'; bless {},$class",
        "my $arg=shift; bless {},shift",
        "{}",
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
fn explicit_empty_import_suppresses_defaults() {
    for (args, unresolved) in [
        ("", false),
        (" 'price'", false),
        (" qw(price)", false),
        (" ()", true),
    ] {
        let r = check(&format!(
            "package Shop; use Exporter 'import'; our @EXPORT=qw(price); sub price {{ 1 }} package Main; use Shop{args}; my $i: Int=price();"
        ));
        assert_eq!(
            r.issues().iter().any(|d| d.code == "Unchecked"),
            unresolved,
            "{args} {:?}",
            r.issues()
        );
    }
}
#[test]
fn file_size_is_fallible_even_after_a_previous_stat() {
    let r = check("my $f='path'; if (-f $f) { my $n: Int = -s $f; }");
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].code, "TypeMismatch");
    let r = check("my $f='path'; my $n: Int = -s $f // die $!; my $p: Int=tell($f);");
    assert!(r.issues().is_empty(), "{:?}", r.issues());
}

#[test]
fn repetition_preserves_list_slots_only_in_list_context() {
    let r = check(
        "my ($a,$b,$c,$d) = (1,'s') x 2; my $t = (1) x 3; my ($empty) = (1) x 0; my @many=(1) x 1000000000;",
    );
    for (key, ty) in [
        ("$a", "Int"),
        ("$b", "Str"),
        ("$c", "Int"),
        ("$d", "Str"),
        ("$t", "Str"),
        ("$empty", "Undef"),
        ("@many", "Array<Int>"),
    ] {
        assert!(
            r.symbols()
                .iter()
                .any(|s| s.declaration && s.name == key && s.notation() == ty),
            "{key} {:?}",
            r.symbols()
        );
    }
}
#[test]
fn all_numeric_alternatives_can_be_used_in_arithmetic() {
    let r =
        check("sub amount($x: Int | Bool) { $x + 1 } sub bad($x: Int | Bool | Undef) { $x + 1 }");
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert!(r.issues()[0].message.contains("Undef"));
}
#[test]
fn post_test_writes_precede_the_first_condition() {
    for (op, errors) in [("do { $i=1 } until $i", 0), ("$i=1 until $i", 1)] {
        let r = check(&format!("my $i; {op}; my $x: Int = $i;"));
        assert_eq!(r.issues().len(), errors, "{op} {:?}", r.issues());
    }
}
#[test]
fn unary_plus_binds_to_an_open_named_unary_operator() {
    let r = check("sub norm {my $s: Str = ucfirst lc +shift;} my $i = lc() + 2;");
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert!(r.issues()[0].message.contains("numeric operand"));
}
#[test]
fn signed_decimal_evidence_is_local_and_requires_a_complete_match() {
    let r = check(
        r"sub read_at($s: Str) {
        if ($s =~ /^-?\d+$/) { my $x=$s+1; }
        if ($s =~ /\d+$/) { my $y=$s+1; }
        if ($s =~ /^[0-9]+$/) { $s='x'; my $z=$s+1; }
    }",
    );
    assert_eq!(r.issues().len(), 2, "{:?}", r.issues());
}
#[test]
fn substr_can_start_at_zero_even_on_the_empty_string() {
    let r = check("my $s: Str = substr('',0,-4); my $v: Str = substr('',2,1);");
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].code, "TypeMismatch");
}

#[test]
fn guarded_index_usage_does_not_impose_numeric_arguments_on_other_paths() {
    let r = check(
        r"
        sub select_item {
            my ($key) = @_;
            my @a = (10, 20);
            return $a[$key] if $key =~ /^-?\d+$/;
            return 0;
        }
        my $s = select_item('fallback');
        my $i = select_item(1);
        my $bad: Int = 'bad';
    ",
    );
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].code, "TypeMismatch");
    assert!(!r.issues()[0].message.contains("select_item"));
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
sub new {{ my $class = {shift}; bless {{@_}}, $class }}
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
fn removing_from_an_undefined_lexical_vivifies_only_a_writable_reference() {
    for op in ["shift", "pop"] {
        let r = check(&format!(
            "my $items; my $first={op} @{{$items}}; my $rest=$items;"
        ));
        assert!(r.issues().is_empty(), "{:?}", r.issues());
        assert!(
            r.symbols()
                .iter()
                .any(|s| s.name == "$first" && s.notation() == "Undef")
        );
        assert!(
            r.symbols()
                .iter()
                .any(|s| s.name == "$rest" && s.ty == kataron::types::Ty::TupleRef(vec![]))
        );
        for value in ["my $items:Undef=undef", "my $items=1"] {
            let r = check(&format!("{value}; {op} @$items;"));
            assert!(
                r.issues().iter().any(|i| i.code == "TypeMismatch"),
                "{:?}",
                r.issues()
            );
        }
    }
}

#[test]
fn removing_from_conditional_references_joins_values_and_storage_separately() {
    for op in ["shift", "pop"] {
        let r = check(&format!(
            "my $r; my $copy=$r; my $first=rand() // {op} @$r; my $item={op} @$r; my $rest=$r; my $old=$copy;"
        ));
        assert!(r.issues().is_empty(), "{op}: {:?}", r.issues());
        for (name, ty) in [
            ("$old", "Undef"),
            ("$item", "Undef"),
            ("$rest", "TupleRef<>"),
        ] {
            assert!(
                r.symbols()
                    .iter()
                    .any(|s| s.declaration && s.name == name && s.notation() == ty),
                "{name}: {:?}",
                r.symbols()
            );
        }
        let r = check(&format!(
            "my $r=rand() ? [1,'end'] : undef; my $item={op} @$r; my $rest=$r;"
        ));
        assert!(r.issues().is_empty(), "{op}: {:?}", r.issues());
        assert!(
            r.symbols()
                .iter()
                .any(|s| s.name == "$rest" && s.ty.definitely_defined())
        );
        let r = check(&format!("my $r=rand() ? 'oops' : undef; {op} @$r;"));
        assert!(r.issues().iter().any(|d| d.code == "TypeMismatch"));
    }
}

#[test]
fn an_unset_postfix_counter_returns_zero_only_for_increment() {
    let r = check(
        "my $i; my $j; my $k; my $l; my $a=$i++; my $b=$j--; my $c=++$k; my $d=--$l; my $x=rand() ? 1 : undef; my $e=$x++; my $v=$j;",
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for (name, ty) in [
        ("$a", "Int"),
        ("$b", "Undef"),
        ("$c", "Int"),
        ("$d", "Int"),
        ("$e", "Int"),
        ("$v", "Int"),
    ] {
        assert!(
            r.symbols()
                .iter()
                .any(|s| s.declaration && s.name == name && s.notation() == ty),
            "{name}: {:?}",
            r.symbols()
        );
    }
}

#[test]
fn numeric_result_facts_keep_storage_and_unaudited_paths_distinct() {
    let r = check(
        r#"
package Stamp;
use constant release => '1.25';
sub current {my $self=shift; my $v=$self->release; return $v >= 1}
sub parse {my ($major) = $_[0] =~ /^([0-9]+)/; return $major || 0;}
sub check {my $x=parse('23'); return $x < 2;}
"#,
    );
    assert!(
        !r.issues().iter().any(|d| d.code == "TypeMismatch"),
        "{:?}",
        r.issues()
    );
    assert!(
        r.symbols()
            .iter()
            .any(|s| s.name == "$v" && s.notation() == "Str")
    );
    for bad in [
        "sub value { if(rand()){return 'x'} return '1.25' } my $n=value()+1;",
        "sub value { if(rand()){return undef} return '12' } my $n=value()+1;",
        "sub value { '12' } my $n: Int=value();",
        "sub value { '12' } my $n=value(); $n='bad'; my $x=$n+1;",
        "sub value { my ($part)=$_[0]=~/(.*)/; $part || 0 } my $x=value('bad')+1;",
    ] {
        let r = check(bad);
        assert!(
            r.issues().iter().any(|d| d.code == "TypeMismatch"),
            "{bad}: {:?}",
            r.issues()
        );
    }
}

#[test]
fn ambient_hash_read_proofs_expire_on_writes_calls_and_joins() {
    let report = |body: &str| {
        check(&format!(
            "sub take($v: Str): Str {{$v}} sub run {{ {body} }}"
        ))
    };
    for body in [
        "if ($ENV{ROOT}) {take($ENV{ROOT})}",
        "return take($ENV{ROOT}) if $ENV{ROOT};",
        "return unless defined $ENV{ROOT}; take($ENV{ROOT});",
        "if (!$ENV{ROOT}) {return} take($ENV{ROOT});",
        "if ($ENV{ROOT}) {my $n=1; take($ENV{'ROOT'})}",
    ] {
        let r = report(body);
        assert!(r.issues().is_empty(), "{body} {:?}", r.issues());
    }
    for body in [
        "if ($ENV{ROOT}) {take($ENV{OTHER})}",
        "if ($ENV{ROOT}) {delete $ENV{ROOT}; take($ENV{ROOT})}",
        "if ($ENV{ROOT}) {unset(); take($ENV{ROOT})}",
        "if ($ENV{ROOT}) {$ENV{ROOT}=undef; take($ENV{ROOT})}",
        "if ($ENV{ROOT}) {my $v=1} take($ENV{ROOT})",
        "if ($ENV{ROOT} && unset()) {take($ENV{ROOT})}",
        "if ($ENV{ROOT}) {if (rand()) {delete $ENV{ROOT}} take($ENV{ROOT})}",
        "if ($ENV{ROOT}) {while (@ARGV) {take($ENV{ROOT}); delete $ENV{ROOT}}}",
        "if ($ENV{ROOT}) {local $ENV{ROOT}; take($ENV{ROOT})}",
        "if ($ENV{ROOT}) {my $v=\\$ENV{ROOT}; undef $$v; take($ENV{ROOT})}",
    ] {
        let r = report(body);
        assert!(
            r.issues()
                .iter()
                .any(|d| d.code == "TypeMismatch" && d.message.contains("of take")),
            "{body} {:?}",
            r.issues()
        );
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
fn cardinality_evidence_expires_on_alias_writes_and_unknown_emission_counts() {
    for body in [
        "my ($x,@a)=@_; push @a,1; return (@a,42)",
        "my ($x,@a)=@_; my @b=map {$_} @a; pop @b if $x;return (@b,42)",
        "my ($x,@a)=@_; my @b=map {$_} @a;my $p=\\@b;push @$p,2;return (@b,42)",
        "my ($x)=@_;my $p=$x;push @$p,1;my @b=@$x;return (@b,42)",
        "my (%p)=@_;$p{k}=[1];my @b=@{$p{k}||[]};return (@b,42)",
        "my ($x,@a)=@_;my @b=grep {$_} @a;return (@b,42)",
        "my ($x,@a)=@_;my @b=map {$_ ? (1,2) : ()} @a;return (@b,42)",
        "my ($x,@a)=@_; return (@a,42) if $x;return (@a,'bad')",
    ] {
        let r = check(&format!("sub f {{ {body} }}"));
        assert!(
            r.result_path_at(4).is_none(),
            "{body} {:?}",
            r.result_path_at(4)
        );
    }
    for args in [
        "$key=>[1]",
        "items=>[@ARGV]",
        "items=>[missing()]",
        "items=>missing()",
        "other=>missing()",
        "items=>[1],'odd'",
        "@ARGV",
    ] {
        let r = check(&format!(
            "sub f {{my (%p)=@_;my @v=@{{$p{{items}} || []}};return (@v,42)}} my ($x,$y)=f({args});"
        ));
        assert!(r.result_path_at(4).is_some());
        assert!(
            r.symbols()
                .iter()
                .filter(|s| s.declaration && matches!(s.name.as_str(), "$x" | "$y"))
                .all(|s| s.notation() != "Int"),
            "{args} {:?}",
            r.symbols()
        );
    }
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
fn iterator_writes_revoke_argument_identity_and_check_element_storage() {
    for body in [
        r#"for (@x) { $_="bad" }"#,
        r#"for my $item (@x) { $item="bad"; last }"#,
        r#"$_="bad" for @x"#,
        r#"for my $item (@x) { $item="bad" if rand() }"#,
        r#"for (@x) { $_="bad"; return (@x,42) }"#,
        r#"my $p=\@x;for (@$p) { $_="bad" }"#,
    ] {
        let r = check(&format!(
            "sub f {{ my @x=@_;{body} return (@x,42) }} my ($result)=f(1);"
        ));
        let slot = r
            .symbols()
            .iter()
            .find(|s| s.name == "$result" && s.declaration)
            .unwrap();
        assert_ne!(slot.notation(), "Int", "{body}");
    }
    let r = check(r#"my @xs: Array<Int>=(1,2); for my $x (@xs) { $x='bad' }"#);
    assert!(
        r.issues().iter().any(|d| d.code == "TypeMismatch"),
        "{:?}",
        r.issues()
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

#[test]
fn writes_invalidate_the_selected_branch_values() {
    for change in [
        r"$x[0]=3",
        r"my $ptr=\@x; $ptr->[0]=3",
        r"for (@x) { $_=3 }",
    ] {
        let r = check(&format!(
            "sub f {{my ($flag,@rest)=@_; my @x=$flag ? ('a',1) : (); {change}; return (@x,@rest)}} my ($result)=f(1,'tag');"
        ));
        let result = r
            .symbols()
            .iter()
            .find(|s| s.declaration && s.name == "$result")
            .unwrap();
        assert_ne!(result.notation(), "Str", "{change}");
    }
}

#[test]
fn grouped_declarations_and_last_indices_feed_the_same_collection_writes() {
    let r = check(
        r#"
    my (@list,%index);
    for my $item (@ARGV) {
        push @list, $item;
        $index{$item}=$#list;
    }
    my $positions=\%index;
    my $xs=\@list;
    my $direct=$#list;
    my $prefix=$#$xs;
    my $braces=$#{$xs};
    my $postfix=$xs->$#*;
    sub observed[IO](): ArrayRef<Int> { say 'read'; [1] }
    sub effect[Pure](): Int { $#{observed()} }
    "#,
    );
    for (name, ty) in [
        ("%index", "Hash<Int>"),
        ("$positions", "HashRef<Int>"),
        ("$direct", "Int"),
        ("$prefix", "Int"),
        ("$braces", "Int"),
        ("$postfix", "Int"),
    ] {
        let symbol = r
            .symbols()
            .iter()
            .find(|s| s.name == name && s.declaration)
            .unwrap();
        assert_eq!(symbol.notation(), ty, "{name}");
    }
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert!(r.issues()[0].code.contains("Effect"), "{:?}", r.issues());
    let bad = check("my $txt='bad'; my $last=$#$txt;");
    assert!(
        bad.issues().iter().any(|d| d.code == "TypeMismatch"),
        "{:?}",
        bad.issues()
    );
}

#[test]
fn last_index_writes_invalidate_positions_and_argument_copies() {
    for resize in [
        r"$#x=-1",
        r"$#{\@x}=-1",
        r"my $ptr=\@x; $#$ptr=-1",
        r"my $ptr=\@x; $ptr->$#*--",
    ] {
        let r = check(&format!(
            "sub f {{ my @x=@_; {resize}; return (@x,'end') }} my ($got)=f(42);"
        ));
        let got = r
            .symbols()
            .iter()
            .find(|s| s.declaration && s.name == "$got")
            .unwrap();
        assert_ne!(got.notation(), "Int", "{resize}");
    }
    let r = check(r"my @a=(1,2); my $p=\@a; $#$p=-1; my $old=$a[1];");
    let old = r
        .symbols()
        .iter()
        .find(|s| s.declaration && s.name == "$old")
        .unwrap();
    assert_eq!(old.notation(), "Int | Undef");
}

#[test]
fn stat_handle_is_contextual_and_cache_proofs_do_not_escape_branches() {
    let r = check(
        r#"
        my $file='f';
        if (-f $file) { my $known = -s _; my $retry = -s $file; my $invalidated = -s _; }
        my $test = -f $file && -s _;
        my $later = -s _;
        if (-e   _) { my $also = -s _; }
        sub other { -f 'another' }
        if (-d $file) { other(); my $called = -s _; }
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for name in [
        "$known",
        "$also",
        "$retry",
        "$invalidated",
        "$later",
        "$called",
    ] {
        let s = r
            .symbols()
            .iter()
            .find(|s| s.name == name && s.declaration)
            .unwrap();
        assert_eq!(
            s.notation(),
            if matches!(name, "$known" | "$also") {
                "Int"
            } else {
                "Int | Undef"
            },
            "{name}"
        );
    }
    assert!(
        check("my $bad=_;")
            .issues()
            .iter()
            .any(|d| d.code == "Unchecked")
    );
}

#[test]
fn paired_delimiters_preserve_capture_shape_and_reject_dynamic_patterns() {
    let r = check(
        r#"sub parse { my $s=shift;
        return unless $s =~ m{\A/([A-Z]{1,4})(?:/(one|two))?\z};
        my $code=$1; my $optional=$2;
        if ($s =~ m!($s)!) {my $dynamic=$1}
        if ($s =~ m{(a)}g) {my $global=$1}
    }"#,
    );
    for (name, ty) in [
        ("$code", "Str"),
        ("$optional", "Str | Undef"),
        ("$dynamic", "Unchecked"),
        ("$global", "Unchecked"),
    ] {
        let s = r
            .symbols()
            .iter()
            .find(|s| s.name == name && s.declaration)
            .unwrap();
        assert_eq!(s.notation(), ty, "{name}");
    }
}

#[test]
fn last_index_vivifies_only_writable_arrays() {
    let r = check(r#"my $x; my $copy=$x; my $end=$#$x; my $new=$x; my $old=$copy;"#);
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for (name, ty) in [
        ("$end", "Int"),
        ("$new", "ArrayRef<Never>"),
        ("$old", "Undef"),
    ] {
        let s = r
            .symbols()
            .iter()
            .find(|s| s.name == name && s.declaration)
            .unwrap();
        assert_eq!(s.notation(), ty);
    }
    assert!(
        check("my $x: Undef=undef; my $end=$#$x;")
            .issues()
            .iter()
            .any(|d| d.code == "TypeMismatch")
    );
}

#[test]
fn list_ranges_distinguish_decimal_strings_from_padded_labels() {
    let r = check(
        r#"my @ids=('1' .. '3'); my @codes=('01' .. '03'); my @letters=('a' .. 'c');
    sub range {my ($x,$y)=@_; my @mixed=("$x" .. "$y")}"#,
    );
    for (name, ty) in [
        ("@ids", "Array<Int>"),
        ("@codes", "Array<Str>"),
        ("@letters", "Array<Str>"),
        ("@mixed", "Array<Int | Str>"),
    ] {
        let s = r
            .symbols()
            .iter()
            .find(|s| s.name == name && s.declaration)
            .unwrap();
        assert_eq!(s.notation(), ty, "{name}");
    }
}

#[test]
fn numeric_demands_after_reference_conversion_do_not_reject_the_original_array() {
    let r =
        check("sub size {my ($x,$limit)=@_; $x=@$x if ref $x; return $x > $limit} size([1,2],3);");
    assert!(!r.issues().iter().any(|d| d.code == "TypeMismatch"));
    assert!(r.issues().iter().any(|d| d.code == "Unchecked"));
    let direct = check("sub plus {my ($v)=@_; return $v+1} plus([]);");
    assert!(direct.issues().iter().any(|d| d.code == "TypeMismatch"));
}

#[test]
fn captured_prefix_rebases_only_an_untouched_callback_tail() {
    let header = "sub sink($label: Str, $n: Int, $key: Str): Int { $n } my $label='row';";
    let relay = format!("{header} my $f=sub {{ return sink($label,@_) }};");
    let good = check(&format!("{relay} $f->(2,'id');"));
    assert!(good.issues().is_empty(), "{:?}", good.issues());
    for (call, code) in [
        ("$f->(1);", "ArityMismatch"),
        ("$f->('bad','id');", "TypeMismatch"),
        ("$f->(1,2);", "TypeMismatch"),
    ] {
        let report = check(&format!("{relay} {call}"));
        assert!(report.issues().iter().any(|d| d.code == code), "{call}");
    }
    assert!(
        check(&format!("{header} my $f=sub {{ sink(1,@_) }};"))
            .issues()
            .iter()
            .any(|d| d.code == "TypeMismatch")
    );
    for value in [
        "sink(shift,@_)",
        "sink(@_,$label)",
        "shift; sink($label,@_)",
        "sink(@more,@_)",
    ] {
        let report = check(&format!("{header} my $f=sub {{ {value} }};"));
        assert!(
            report.issues().iter().any(|d| d.code == "Unchecked"),
            "{value}"
        );
    }
}

#[test]
fn newly_appended_values_bound_offsets_until_a_resize() {
    let r = check(
        r#"sub sizes { my ($s,@more)=@_;
        my @a; push @a,length($s); my $last=$a[-1]; my $prior=$a[-2];
        my $alias=\@a; pop @$alias; my $gone=$a[-1];
        my @b; unshift @b,1,2; my $second=$b[1];
        my @c; push @c, @more; my $maybe=$c[-1];
    }"#,
    );
    for (name, ty) in [
        ("$last", "Int"),
        ("$prior", "Int | Undef"),
        ("$gone", "Int | Undef"),
        ("$second", "Int"),
    ] {
        let s = r
            .symbols()
            .iter()
            .find(|s| s.declaration && s.name == name)
            .unwrap();
        assert_eq!(s.notation(), ty, "{name}");
    }
    assert!(
        check("sub tail(@args: Int) { my @a; push @a, @args;my $n: Int = $a[-1] }")
            .issues()
            .iter()
            .any(|d| d.code == "TypeMismatch")
    );
}

#[test]
fn last_index_vivifies_unconstrained_nested_slots_but_respects_declared_storage() {
    let good = check("my $groups=[[1]]; my $last=$#{$groups->[4]};");
    assert!(good.issues().is_empty(), "{:?}", good.issues());
    for src in [
        "my $groups: ArrayRef<Int>=[1];my $n=$#{$groups->[0]};",
        "my $groups=[1];my $n=$#{$groups->[0]};",
    ] {
        assert!(check(src).issues().iter().any(|d| d.code == "TypeMismatch"));
    }
}

#[test]
fn decimal_guards_require_digits_on_every_complete_path() {
    for (pattern, numeric) in [
        (r"/\A[0-9]{1,9}\z/", true),
        (r"m{\A[+-]?[0-9]{2,}\z}", true),
        (r"/^(?:0|[1-9][0-9]{0,6})$/", true),
        (r"/\A([0-9]{2})([0-9]*)\z/", true),
        (r"/\A[0-9]{0,9}\z/", false),
        (r"/^[-+]?[0-9]*$/", false),
        (r"/^[0-9]{1,9}/", false),
        (r"/[0-9]{1,9}$/", false),
        (r"/^[0-9]{1,9}|x$/", false),
        (r"/^(?:1|x)$/", false),
        (r"/^[0-9]+$/m", false),
        (r"/^[0-9]+$/g", false),
        (r"/\A$other\z/", false),
    ] {
        let report = check(&format!(
            "sub read_count($s: Str, $other: Str) {{ return 0 unless $s =~ {pattern}; my $copy = $s; return $s + 1; }}"
        ));
        assert!(
            report
                .symbols()
                .iter()
                .any(|s| s.declaration && s.name == "$copy" && s.notation() == "Str")
        );
        let errors = report.issues();
        assert_eq!(errors.len(), usize::from(!numeric), "{pattern}: {errors:?}");
        if !numeric {
            assert!(errors[0].message.contains("numeric operand"));
        }
    }
}

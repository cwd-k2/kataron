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

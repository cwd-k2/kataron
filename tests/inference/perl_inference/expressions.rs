use super::check;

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

use super::{analyze, types};

#[test]
fn counted_array_initialization_excludes_holes_and_larger_bounds() {
    let r = analyze(
        r#"
my @counts; my $i;
for ($i=0;$i<32;$i++){$counts[$i]=0;}
$counts[0]=1;
for ($i=0;$i<32;$i++){my $value=$counts[$i];}
for ($i=0;$i<33;$i++){my $outside=$counts[$i];}
my @holes;
for ($i=0;$i<32;$i++){$holes[$i]=1 if $i%2;}
my $missing=$holes[8];
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    types(
        &r,
        &[
            ("$value", "Int"),
            ("$outside", "Int | Undef"),
            ("$missing", "Int | Undef"),
        ],
    );
}

#[test]
fn scalar_constants_keep_package_identity_and_compose() {
    let r = analyze(
        r#"
use constant MASK => (1 << 4);
use constant BOTH => MASK | 2;
package Other;
use constant MASK => "blue";
my $own=MASK;
my $main=::MASK;
my $combined=main::BOTH();
package main;
my $again=MASK;
my $wrong: Str=BOTH;
"#,
    );
    types(
        &r,
        &[
            ("$own", "Str"),
            ("$main", "Int"),
            ("$combined", "Int"),
            ("$again", "Int"),
        ],
    );
    assert_eq!(
        r.issues().iter().map(|i| i.code).collect::<Vec<_>>(),
        ["TypeMismatch"],
        "{:?}",
        r.issues()
    );
}

#[test]
fn constant_lists_have_distinct_scalar_and_list_results() {
    let r = analyze(
        r#"
use constant PAIR => 'MUG', 1800;
use constant COLORS => qw(red blue);
use constant +{ FIRST => 'a', SECOND => 2 };
my ($sku,$price)=PAIR;
my $n=PAIR();
my ($a,$b)=COLORS;
my $name=FIRST;
my $two=SECOND;
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    types(
        &r,
        &[
            ("$sku", "Str"),
            ("$price", "Int"),
            ("$n", "Int"),
            ("$a", "Str"),
            ("$b", "Str"),
            ("$name", "Str"),
            ("$two", "Int"),
        ],
    );
}

#[test]
fn constant_expressions_stay_static_and_local_bindings_restore_outer_slots() {
    let r = analyze(
        r#"
use constant LINUX => $^O eq 'linux';
use constant POS => $] >= 5.036 ? 1 : -1;
use constant DEF => $ENV{APP_STAGE} // 'dev';
use constant BAD => run_now();
my $flag = LINUX; my $direction=POS; my $stage=DEF; my $bad=BAD;
our $x = 'outer'; our $y = 1;
{
    local ($x,$y) = ($y,$x);
    my $ix=$x; my $iy=$y;
    { local $x; my $nx=$x; }
    my $ox=$x;
    local ($@, $!);
}
my $after=$x; my $after2=$y;
"#,
    );
    types(
        &r,
        &[
            ("$flag", "Bool"),
            ("$direction", "Int"),
            ("$stage", "Str"),
            ("$bad", "Unchecked"),
            ("$ix", "Int"),
            ("$iy", "Str"),
            ("$nx", "Undef"),
            ("$ox", "Int"),
            ("$after", "Str"),
            ("$after2", "Int"),
        ],
    );
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert!(r.issues()[0].message.contains("constant initializer"));
}

#[test]
fn only_absent_scalar_slots_are_padded() {
    let r = analyze(
        r#"
sub extract($items: ArrayRef<Int>, $optional: ArrayRef<Int | Undef>) {
    my ($one, @more) = @$items;
    my ($two, @rest) = @$optional;
    my $bad: Str = $more[0] // 0;
}
"#,
    );
    types(
        &r,
        &[
            ("$one", "Int | Undef"),
            ("@more", "Array<Int>"),
            ("$two", "Int | Undef"),
            ("@rest", "Array<Int | Undef>"),
        ],
    );
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].code, "TypeMismatch");
}

#[test]
fn quoted_words_preserve_numeric_evidence_per_position() {
    let r = analyze(
        r#"
my ($m, $s, $n) = qw(-2 none 0);
my $ok = $m - $n;
my $bad = $s - $n;
$m = 'missing';
my $changed = $m + 1;
my ($tag, $value) = ('x', qw(4));
my $count = $value + 1;
my $contract: Int = $value;
"#,
    );
    types(
        &r,
        &[
            ("$m", "Str"),
            ("$s", "Str"),
            ("$n", "Str"),
            ("$value", "Str"),
        ],
    );
    assert_eq!(r.issues().len(), 3, "{:?}", r.issues());
    assert!(r.issues().iter().all(|d| d.code == "TypeMismatch"));
}

#[test]
fn uncertain_dereferences_cannot_supply_a_list_of_one_reference() {
    let r = analyze(
        r#"
my %rows = (full => [1], empty => undef);
while (my ($k, $items) = each %rows) {
    my ($first, @tail) = @$items;
    next unless defined $items;
    my ($known, @others) = @$items;
}
"#,
    );
    types(
        &r,
        &[
            ("$first", "Unchecked"),
            ("@tail", "Array<Unchecked>"),
            ("$known", "Int | Undef"),
            ("@others", "Array<Int>"),
        ],
    );
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].code, "Unchecked");
}

#[test]
fn unknown_list_length_and_definite_missing_arguments_stay_distinct() {
    let r = analyze(
        r#"
sub expand($r: ArrayRef<Int> | Undef) { @$r }
sub need($n: Num) { $n + 1 }
my ($first, $second, $third) = expand([1,2,3]);
need($third);
my ($a, $b, $short) = (1,2);
need($short);
need([]);
"#,
    );
    types(&r, &[("$third", "Unchecked"), ("$short", "Undef")]);
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["Unchecked", "Unchecked", "TypeMismatch", "TypeMismatch"]
    );
}

#[test]
fn map_outputs_retain_their_own_sites_and_uncertainty() {
    let src = r#"
sub take($ids: ArrayRef<Int>): Int { 1 }
sub give { my $x=shift; take([map { $_ ? $x : [] } 1,2]); }
take([map { 3; (1, [], 4) } 1,2]);
take([map { 1; $_ ? 1 : [] } 1,2]);
take([map { [] } ()]);
take([map { $_ ? () : (1,2) } 1,2]);
take([map { ('a',3) } 1,2]);
take([grep { [] } 1,2]);
"#;
    let r = analyze(src);
    let sites = r
        .issues()
        .iter()
        .map(|d| (d.code, &src[d.span.clone()]))
        .collect::<Vec<_>>();
    assert_eq!(
        sites,
        [
            ("Unchecked", "$x"),
            ("TypeMismatch", "[]"),
            ("TypeMismatch", "[]"),
            ("TypeMismatch", "[]"),
            ("TypeMismatch", "'a'")
        ],
        "{:?}",
        r.issues()
    );
}

#[test]
fn map_preserves_fresh_arrays_and_nested_and_empty_lists() {
    let src = r#"
sub many($v: ArrayRef<ArrayRef<Num>>) { }
my $count: Int = map { [] } 1,2;
many([map { [1] } 1,2]);
many([map { [] } 1,2]);
sub ids($v: ArrayRef<Int>) { }
ids([map { map { $_ ? [] : 2 } $_ } 1,2]);
ids([map { $_ ? () : (1,2) } 1,2]);
my @ids: Array<Int> = (1,2);
push @ids, map { (1,'bad') } 1,2;
"#;
    let r = analyze(src);
    let sites = r
        .issues()
        .iter()
        .map(|d| (d.code, &src[d.span.clone()]))
        .collect::<Vec<_>>();
    assert_eq!(
        sites,
        [("TypeMismatch", "[]"), ("TypeMismatch", "'bad'")],
        "{:?}",
        r.issues()
    );
}

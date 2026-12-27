use super::{analyze, types};

#[test]
fn decimal_evidence_only_satisfies_inferred_numeric_demand() {
    let r = analyze(
        r#"
sub inferred { my ($n)=@_; $n+1 }
sub explicit($n: Num): Num { $n+1 }
my $arg=shift;
die unless $arg =~ /^\d+$/;
my $ok=inferred($arg);
my $bad=explicit($arg);
$arg="abc"; my $wrong=inferred($arg);
"#,
    );
    types(&r, &[("$ok", "Num")]);
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["TypeMismatch", "TypeMismatch"],
        "{:?}",
        r.issues()
    );
}

#[test]
fn aggregate_text_conversions_are_visible_without_inventing_a_string_contract() {
    let r = analyze(
        r#"
sub parse { my ($s)=@_; my @parts=split /,/, $s; return 1 }
sub bridge { my ($tag,$value)=@_; parse($value) }
sub matches { my $s=shift; $s =~ /^a/ && $s =~ s/a/b/; 1 }
my $ok=bridge('x', 'a,b');
my $number=parse(42);
my $a=bridge('x', []);
my $b=matches(+{});
my $file=[]; die unless -f $file;
"#,
    );
    types(
        &r,
        &[
            ("$ok", "Int"),
            ("$number", "Int"),
            ("$a", "Int"),
            ("$b", "Int"),
        ],
    );
    let issues = r.issues();
    assert_eq!(issues.len(), 3, "{issues:?}");
    for (issue, op) in issues.iter().zip(["split", "pattern", "file test"]) {
        assert_eq!(issue.code, "Unchecked");
        assert!(issue.message.contains(op), "{issue:?}");
    }
}

#[test]
fn conversion_observations_do_not_cross_guards_writes_or_explicit_coercion() {
    let r = analyze(
        r#"
sub safe { my $x=shift; return 0 if ref $x; my @v=split /,/, $x; 1 }
sub edited { my $x=shift; $x="abc"; $x =~ /c/; 1 }
sub branch { my ($flag,$x)=@_; if ($flag) { my @v=split /,/, $x; } 1 }
sub short { my ($flag,$x)=@_; $flag && $x =~ /a/; 1 }
sub explicit_text { my $x=shift; my @v=split /,/, "$x"; 1 }
sub check_parts { my $s=shift; my @p=split /,/, $s; 1 }
safe([]); edited([]); branch(0,[]); short(0,[]); explicit_text([]);
my $ref=[]; check_parts("$ref"); check_parts(0); check_parts('');
my @nested = ([], []); my @parts = split /,/, scalar @nested;
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
}

#[test]
fn bare_ref_partitions_known_alternatives_without_guessing_reference_kind() {
    let r = analyze(
        r#"
my $result = shift ? +{ n => 8 } : 'short';
if (ref $result) { my $v=$result->{n} } else { my $error=$result }
my $joined=$result;
die unless ref $result;
my $n=$result->{n};
my $mixed = shift ? [1] : $result;
if (ref $mixed) { my $still=$mixed; }
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    types(
        &r,
        &[
            ("$v", "Int"),
            ("$error", "Str"),
            ("$joined", "+{ n: Int } | Str"),
            ("$n", "Int"),
        ],
    );
    let mixed = r
        .symbols()
        .iter()
        .find(|s| s.name == "$still" && s.declaration)
        .unwrap()
        .notation();
    assert!(
        mixed.contains("ArrayRef") && mixed.contains("n: Int"),
        "{mixed}"
    );
}

#[test]
fn ref_or_a_second_test_only_excludes_text_on_the_fallthrough() {
    let r = analyze(
        r#"
sub normalize($body: Str | ArrayRef<Str>, $other: Bool) {
    if (!ref $body or $other) { my $either = $body; return [$body] }
    else { my $array = $body; return $body }
}
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    types(
        &r,
        &[
            ("$either", "ArrayRef<Str> | Str"),
            ("$array", "ArrayRef<Str>"),
        ],
    );
}

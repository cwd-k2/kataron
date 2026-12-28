use super::{codes, inferred, report};

#[test]
fn loop_and_guard_facts_expire() {
    let r = report(
        r#"
        my $n=4; my @a=(0,) x $n; my $last=$n-1;
        for my $i(0..$last) {my $safe=$a[$i]; $i=100; my $unsafe=$a[$i];}
        my $flag=shift; my $opt; $opt=3 if $flag;
        if ($flag) {my $val=$opt;}
        $flag=1;
        if ($flag) {my $maybe=$opt;}
        my $found; for my $v(1..4){$found=1; last;}
        my $after=$found;
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for name in ["$safe", "$val"] {
        assert_eq!(inferred(&r, name), "Int");
    }
    for name in ["$unsafe", "$maybe", "$after"] {
        assert_eq!(inferred(&r, name), "Int | Undef", "{name}");
    }
}

#[test]
fn numeric_guards_are_lexical_and_dont_change_string_contracts() {
    let r = report(
        r#"
        use Scalar::Util qw(looks_like_number);
        my $input='42';
        if(looks_like_number($input)){my $sum=$input+1;my $text=$input;}
        my $b=sprintf('%d',42); my $ok=$b+1;
        my $raw='bad';my $bad=$raw+1;
    "#,
    );
    assert_eq!(inferred(&r, "$text"), "Str");
    assert_eq!(inferred(&r, "$b"), "Str");
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["TypeMismatch"],
        "{:?}",
        r.issues()
    );
    assert!(
        codes("my $x='bad'; if(Scalar::Util::looks_like_number($x)){ $x='bad'; my $y=$x+1;}")
            .contains(&"TypeMismatch")
    );
    assert!(codes("my $bad: Int=Scalar::Util::refaddr(undef);").contains(&"TypeMismatch"));
    assert!(codes("sub looks_like_number($s: Str): Int {1} my $x='abc'; if(looks_like_number($x)){my $n=$x+1;}").contains(&"TypeMismatch"));
}

#[test]
fn captures_keep_text_and_match_failure() {
    let r = report(
        r#"
        my ($len) = '15' =~ /^([0-9]+)$/;
        my ($first,$last)='1-7' =~ /^(\d+)-(\d*)$/;
        my $total=$len+$last-$first;
        my $ref=+{};my $address=Scalar::Util::refaddr($ref);
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for name in ["$len", "$first", "$last"] {
        assert_eq!(inferred(&r, name), "Str | Undef");
    }
    assert_eq!(inferred(&r, "$total"), "Num");
    assert_eq!(inferred(&r, "$address"), "Int");
    for s in [
        r#"my ($n)='42'=~/(\d+)/; my $x: Int=$n;"#,
        r#"my ($n)='42'=~/(\d+)/; $n='oops'; my $x=$n+1;"#,
        "my $s='no'; my $x=Scalar::Util::refaddr($s)==Scalar::Util::refaddr($s);",
    ] {
        assert!(codes(s).contains(&"TypeMismatch"), "{s}");
    }
}

#[test]
fn index_evidence_expires_on_resize_and_does_not_cover_conditional_pushes() {
    let r = report(
        r#"
        my @keys=@_; my @lens;
        for (@keys){push @lens,length("$_");}
        for my $i (0..$#keys){my $inside=$lens[$i];}
        my $outside=$lens[8];
        push @keys,'extra';
        for my $j (0..$#keys){my $changed=$lens[$j];}
        my @some;
        for (@keys){push @some,length("$_") if $_;}
        for my $k (0..$#keys){my $partial=$some[$k];}
    "#,
    );
    assert_eq!(inferred(&r, "$inside"), "Int", "{:?}", r.issues());
    for name in ["$outside", "$changed", "$partial"] {
        assert!(
            inferred(&r, name).contains("Undef"),
            "{name}: {}",
            inferred(&r, name)
        );
    }
}

#[test]
fn split_can_only_use_a_matching_live_capture() {
    for (pre, pat, defined) in [
        ("", r"/(\t)/", true),
        ("", r"/\t/", false),
        ("", r"/(,)/", false),
        ("$s='';", r"/(\t)/", false),
    ] {
        let r = report(&format!(
            r#"sub measure {{
            my $s=shift; return 0 if $s !~ /\t/; {pre}
            my $last;
            for my $part (split({pat},$s)) {{ $last=length $part; }}
            my $result=$last;
        }}"#
        ));
        assert_eq!(
            inferred(&r, "$result"),
            if defined { "Int" } else { "Int | Undef" },
            "{pre} {pat}"
        );
    }
}

#[test]
fn lexical_guards_do_not_launder_bad_operands_or_declared_storage() {
    for source in [
        r"my $n='-oops'; $n =~ s/^\-//; my $bad=$n+1;",
        r"my ($a,$b)=split /e/, 'nope'; $a =~ s/^\-//; my $bad=$a+1;",
        r"my $x: +{width: Int} = +{width=>1}; $x->{width} ||= 'wide';",
        r"my @a: Array<Int> = (2,3); push @a, (shift ? 'oops' : 4);",
        r"my $s: Str='no'; my $v=$s+2;",
    ] {
        assert!(
            codes(source).contains(&"TypeMismatch"),
            "{source}: {:?}",
            codes(source)
        );
    }
    assert!(
        codes("my $h=+{}; my $ok=!$h->{x} || $h->{x}==0; my $bad=$h->{oops};")
            .contains(&"UnknownField")
    );
}

#[test]
fn defined_index_and_file_test_facts_require_a_live_guard() {
    let r = report(
        r#"
        my @a: Array<Int> = (1, 2); my $i=shift;
        if(defined $a[$i]){
            my $value=$a[$i];
            $i=9;
            my $changed=$a[$i];
        }
        if(-r _){ my @st=stat(_); my $atime=$st[8]; }
        my @maybe=stat(_); my $stime=$maybe[8];
    "#,
    );
    for key in ["$value", "$atime"] {
        assert_eq!(inferred(&r, key), "Int", "{key} {:?}", r.issues());
    }
    for key in ["$changed", "$stime"] {
        assert_eq!(inferred(&r, key), "Int | Undef", "{key} {:?}", r.issues());
    }
}

#[test]
fn unary_prototypes_use_the_same_projection_as_explicit_calls() {
    for expression in ["refaddr $a == refaddr $b", "refaddr($a) == refaddr($b)"] {
        for (a, b) in [("+{}", "+{}"), ("undef", "+{}"), ("+{}", "'bad'")] {
            let source = format!(
                "use Scalar::Util qw(refaddr); my $a={a}; my $b={b}; my $equal={expression};"
            );
            let r = report(&source);
            if a == b {
                assert!(r.issues().is_empty(), "{source} {:?}", r.issues());
                assert_eq!(inferred(&r, "$equal"), "Bool");
            } else {
                assert!(
                    codes(&source).contains(&"TypeMismatch"),
                    "{source} {:?}",
                    r.issues()
                );
            }
        }
    }
}

use super::check;

fn expect(source: &str, declarations: &[(&str, &str)]) {
    let report = check(source);
    assert!(report.issues().is_empty(), "{:?}", report.issues());
    for &(name, ty) in declarations {
        let symbol = report
            .symbols()
            .iter()
            .find(|s| s.declaration && s.name == name)
            .unwrap_or_else(|| panic!("missing {name}"));
        assert_eq!(symbol.notation(), ty, "{name}");
    }
}

#[test]
fn output_operators_preserve_effects_and_evaluate_operands_once() {
    expect(
        r#"
        use v5.40;
        sub implicit { say; }
        sub explicit { say $_ }
        sub empty { say() }
        sub handle { say STDOUT 'hello' }
        sub list { say 'count', 3 }
        sub qualified { CORE::say; }
        sub bare_print { print; }
        sub bare_warn { warn; }
        sub bare_die { die; }
        sub never_printed { say die 'oops' }
        sub sequence { my @a=(1,2); say shift @a; shift @a }
        sub key { my $r=+{say=>42}; $r->{say} }
    "#,
        &[
            ("implicit", "[IO]() -> Bool"),
            ("explicit", "[IO]() -> Bool"),
            ("empty", "[IO]() -> Bool"),
            ("handle", "[IO]() -> Bool"),
            ("list", "[IO]() -> Bool"),
            ("qualified", "[IO]() -> Bool"),
            ("bare_print", "[IO]() -> Bool"),
            ("bare_warn", "[IO]() -> Bool"),
            ("bare_die", "[Exn]() -> Never"),
            ("never_printed", "[Exn]() -> Never"),
            ("sequence", "[IO | State]() -> Int"),
            ("key", "[Pure]() -> Int"),
        ],
    );
    for call in ["say;", "say();", "print;", "warn;"] {
        let report = check(&format!("sub f[Pure](): Bool {{ {call} }}"));
        assert_eq!(
            report.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
            ["EffectMismatch"],
            "{call}"
        );
    }
    for call in ["say;", "say()", "say $_"] {
        let report = check(&format!("for (+{{ id=>1 }}) {{ {call} }}"));
        assert!(
            report
                .issues()
                .iter()
                .any(|d| d.message.contains("say may stringify")),
            "{call} {:?}",
            report.issues()
        );
    }
}

#[test]
fn imports_and_local_subs_keep_their_own_contracts() {
    expect(
        r#"
        package A;
        use Exporter 'import';
        our @EXPORT=qw(say);
        sub say[Pure]($n: Int): Int { $n }
        sub local_call { say(42) }
        package B;
        use A;
        sub imported { say(42) }
        sub forced { CORE::say(42) }
    "#,
        &[
            ("local_call", "[Pure]() -> Int"),
            ("imported", "[Pure]() -> Int"),
            ("forced", "[IO]() -> Bool"),
        ],
    );
}

#[test]
fn conditional_rules_refine_the_signature_at_the_call_site() {
    expect(
        r#"
        sub missing { length undef }
        sub known { length 'x' }
        sub optional($x: Str | Undef) { length $x }
        sub unchecked { my $s=shift; length($s) }
        sub now { my $z=gmtime; $z }
        sub epoch { my $z=gmtime 0; $z }
        sub prefix { substr('a',0) }
        sub replace { my $z='abc'; substr($z,0,2,'ok') }
        sub fresh { bless +{a=>1},'X' }
        sub existing { my $ref=+{a=>1}; bless $ref,'X' }
        sub incoming { shift }
        sub remove { my @a=(1,2); pop @a }
    "#,
        &[
            ("missing", "[Pure]() -> Undef"),
            ("known", "[Pure]() -> Int"),
            ("optional", "[Pure](Str | Undef) -> Int | Undef"),
            ("unchecked", "[Pure](Unchecked) -> Int | Undef"),
            ("now", "[IO]() -> Str"),
            ("epoch", "[Pure]() -> Str"),
            ("prefix", "[Pure]() -> Str"),
            ("replace", "[State]() -> Str"),
            ("fresh", "[Pure]() -> +{ a: Int }"),
            ("existing", "[State]() -> +{ a: Int }"),
            ("incoming", "[Pure]() -> Unchecked"),
            ("remove", "[State]() -> Int"),
        ],
    );
}

#[test]
fn context_and_buffer_contracts_share_the_standard_library() {
    expect(
        r#"
        my @lines=<STDIN>; my $one=readline(STDIN);
        my %record=(id=>42);
        my @k=keys %record; my @v=values %record;
        my ($key,$val)=each %record;
        my $count=keys %record;
        my $size=read(STDIN,my $buffer,4);
        my $when=time;
        my $root=sqrt(9);
    "#,
        &[
            ("@lines", "Array<Str>"),
            ("$one", "Str | Undef"),
            ("@k", "Array<Str>"),
            ("@v", "Array<Int>"),
            ("$key", "Str | Undef"),
            ("$val", "Int | Undef"),
            ("$count", "Int"),
            ("$size", "Int | Undef"),
            ("$when", "Int"),
            ("$root", "Num"),
        ],
    );
    for (expr, code) in [
        ("read(STDIN,my $buf,'oops')", "TypeMismatch"),
        ("read(STDIN,my $buf)", "ArityMismatch"),
        ("CORE::rename('only')", "ArityMismatch"),
    ] {
        let report = check(expr);
        assert!(
            report.issues().iter().any(|d| d.code == code),
            "{expr} {:?}",
            report.issues()
        );
    }
}

#[test]
fn nonreturning_core_labels_and_weak_location_operators() {
    // Analysis only. Executing a dump would terminate the process.
    expect(
        r#"
        use v5.40;
        sub no_label { CORE::dump; say 'unreachable' }
        sub label { CORE::dump LABEL; }
        sub dynamic($s: Str) { CORE::dump $s }
        sub label_dies { CORE::dump die 'oops' }
        sub scalar_lock { my $x=42; lock $x }
        sub array_lock { my @xs=(1,2); lock @xs }
        sub hash_lock { my %h=(id=>42); lock %h }
        sub action { say 42 }
        sub sub_lock { lock &action }
        package Shadow;
        sub lock[Pure]($x: Int): Int { $x }
        sub local_lock { my $x=42; lock($x) }
        sub forced { my $x=42; CORE::lock($x) }
        "#,
        &[
            ("no_label", "[Exn | IO]() -> Never"),
            ("label", "[Exn | IO]() -> Never"),
            ("dynamic", "[Exn | IO](Str) -> Never"),
            ("label_dies", "[Exn]() -> Never"),
            ("scalar_lock", "[Exn | State]() -> Int"),
            ("array_lock", "[Exn | State]() -> ArrayRef<Int>"),
            ("hash_lock", "[Exn | State]() -> +{ id: Int }"),
            ("sub_lock", "[Exn | State]() -> [IO]() -> Bool"),
            ("local_lock", "[Pure]() -> Int"),
            ("forced", "[Exn | State]() -> Int"),
        ],
    );
    for (expr, code) in [
        ("dump;", "Syntax"),
        ("lock 1;", "TypeMismatch"),
        ("lock();", "ArityMismatch"),
        ("CORE::dump(1,2);", "ArityMismatch"),
    ] {
        let report = check(expr);
        assert!(
            report.issues().iter().any(|d| d.code == code),
            "{expr} {:?}",
            report.issues()
        );
    }
}

#[test]
fn successful_lists_follow_the_selected_declaration_and_cache() {
    expect(
        r#"
        if (my @s=CORE::stat('abc')) {
            my $mode=$s[2];
            my @again=stat(_); my $cached=$again[3];
            time(); my @later=stat(_); my $maybe=$later[3];
        }
        if (my @l=lstat('abc')) { my $inode=$l[1]; }
        if (my ($dev, undef, $bits) = (CORE::stat('abc'))) {
            my $confirmed = $bits;
            my @same = stat(_);
            my $again_mode = $same[2];
        }
        my ($left, $right) = stat('abc');
        my $unproven = $right;
        package Custom;
        use Exporter 'import';
        our @EXPORT=qw(stat);
        sub stat[Pure]($path: Str): Tuple<Str, Str> { ('ok','yes') }
        package Client;
        use Custom;
        if (my @s=stat('abc')) { my $word=$s[0]; }
        "#,
        &[
            ("$mode", "Int"),
            ("$cached", "Int"),
            ("$maybe", "Int | Undef"),
            ("$inode", "Int"),
            ("$confirmed", "Int"),
            ("$again_mode", "Int"),
            ("$unproven", "Int | Undef"),
            ("$word", "Str"),
        ],
    );
}

#[test]
fn array_edits_observe_side_effects_in_operand_order() {
    expect(
        r#"
        my @items=(1,'abc');
        my $removed=splice(@items,0,1,shift @items);
        my $next=shift @items;
        my $empty=shift @items;
        "#,
        &[("$removed", "Str"), ("$next", "Int"), ("$empty", "Undef")],
    );
}

#[test]
fn sequence_stores_check_the_selected_path_and_its_contract() {
    for source in [
        "sub f($r: ArrayRef<Int>) { splice @$r,0,1,'bad' }",
        "sub f($r: +{ list: ArrayRef<Int> }) { splice @{$r->{list}},0,1,'bad' }",
        "sub f($r: +{ list: ArrayRef<Int> }) { my $a=$r->{list}; splice @$a,0,1,'bad' }",
        "my $r=+{list=>[1,2]}; splice @{$r->{list}},0,1,'bad'; my $n: Int=$r->{list}[0] // 0;",
    ] {
        let report = check(source);
        assert_eq!(
            report.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
            ["TypeMismatch"],
            "{source}"
        );
    }
    expect(
        r#"
        my $r=+{nested=>+{xs=>[1,2]}, sibling=>'keep'}; my $other=$r;
        my $list=$other->{nested}{xs};
        splice @{$r->{nested}{xs}},0,1,'s';
        my $v=$other->{nested}{xs}[0]; my $s=$r->{sibling}; my $x=$list->[0];
        my $h=+{data=>[1]}; my $child=$h->{data};
        splice @$child,0,1,'s'; my $inside=$h->{data}[0];
        my $a=[1]; my $holder=+{data=>$a}; push @$a,'s'; my $stored=$holder->{data}[0];
    "#,
        &[
            ("$v", "Int | Str | Undef"),
            ("$s", "Str"),
            ("$x", "Int | Str | Undef"),
            ("$inside", "Int | Str | Undef"),
            ("$stored", "Int | Str | Undef"),
        ],
    );
}

#[test]
fn sequence_stores_save_identity_and_evaluate_each_selector_once() {
    let report = check(
        r#"
        my @sets=([1],[2]); my @keys=(0,'second');
        splice @{$sets[shift @keys]},0,1,'x'; my $next=shift @keys;
        my $unproven=$sets[0][0];
    "#,
    );
    // A dynamic selector loses evidence. It must not lose its effect or
    // preserve the old element type as if no update had happened.
    assert_eq!(
        report.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["Unchecked"]
    );
    for (name, ty) in [("$next", "Str"), ("$unproven", "Unchecked")] {
        assert_eq!(
            report
                .symbols()
                .iter()
                .find(|s| s.declaration && s.name == name)
                .unwrap()
                .notation(),
            ty
        );
    }
    expect(
        r#"
        my $a=[1,2]; my $t=$a; splice @$a,0,1,($a=['new']);
        my $fresh=$a->[0]; my $old=$t->[0];
        my $left=[1]; my $right=[2]; my $q=shift ? $left : $right;
        splice @$left,0,1,'s'; my $maybe=$q->[0]; my $untouched=$right->[0];
        my @a=(1,'hi'); push @a,shift @a; my $head=shift @a;
    "#,
        &[
            ("$fresh", "Str | Undef"),
            ("$old", "ArrayRef<Str> | Int | Undef"),
            ("$maybe", "Int | Str | Undef"),
            ("$untouched", "Int | Undef"),
            ("$head", "Str"),
        ],
    );
}

#[test]
fn aborted_operands_keep_only_effects_reached_before_the_exit() {
    for call in [
        "push @a, die 'x'",
        "unshift @a, die 'x'",
        "splice @a,0,1,die 'x'",
        "push @a,(die 'x'),say 1",
        "open my $fh,'<',die 'x'",
        "read(STDIN,my $buf,die 'x')",
        "sysread(STDIN,my $buf,die 'x')",
        "chomp(my $s=die 'x')",
        "bless(+{},die 'x')",
        "say die 'x'",
    ] {
        expect(
            &format!("sub f {{ my @a=(1); {call} }}"),
            &[("f", "[Exn]() -> Never")],
        );
    }
    expect(
        "sub f { my @a=(1); push @a,time(),die 'x' }",
        &[("f", "[Exn | IO]() -> Never")],
    );
}

#[test]
fn resolved_operations_survive_grouping_qualification_and_shadowing() {
    for condition in [
        "wantarray()",
        "wantarray( )",
        "(wantarray)",
        "(CORE::wantarray( ))",
    ] {
        expect(
            &format!("sub f {{ {condition} ? (1,2) : 's' }}"),
            &[("f", "[Pure]() -> scalar Str / list Tuple<Int, Int>")],
        );
    }
    expect(
        r#"
        use v5.40;
        package Custom;
        use Exporter 'import';
        our @EXPORT=qw(bless wantarray gettimeofday);
        sub bless[Pure]($x: Any,$s: Str): Str { 'local' }
        sub wantarray[Pure](): Bool { 1 == 1 }
        sub gettimeofday[Pure](): Str { 'other' }
        package Client;
        use Custom;
        sub wrapped($x){bless(+{x=>$x},'C')}
        my $from=wrapped(5);
        sub local_test { wantarray() ? (1,2) : 's' }
        my $tm=gettimeofday();
        sub genuine($x){CORE::bless(+{x=>$x},'C')}
        sub unary($x){CORE::bless +{x=>$x},'C'}
        my $v=genuine(42)->{x};
    "#,
        &[
            ("wrapped", "[Pure](Unchecked) -> Str"),
            ("$from", "Str"),
            ("local_test", "[Pure]() -> Int | Str"),
            ("$tm", "Str"),
            ("genuine", "<T1: Type>[Pure](T1) -> +{ x: T1 }"),
            ("unary", "<T1: Type>[Pure](T1) -> +{ x: T1 }"),
            ("$v", "Int"),
        ],
    );
}

#[test]
fn successful_destinations_and_module_contracts_round_trip() {
    expect(
        r#"
        use Time::HiRes qw(gettimeofday);
        sub first { gettimeofday() }
        sub second { Time::HiRes::gettimeofday() }
        sub before { my $s; if(open $s,'<','file') { return $s } die }
        sub inline { if(open my $s,'<','file') { return $s } die }
        sub directory { my $d; opendir($d,'.') or die; $d }
        sub consume($d: DirHandle): DirHandle { $d }
        if (opendir(my $dh,'.')) { my $handle=consume($dh); }
    "#,
        &[
            ("first", "[IO]() -> scalar Num / list Tuple<Int, Int>"),
            ("second", "[IO]() -> scalar Num / list Tuple<Int, Int>"),
            ("before", "[Exn | IO]() -> IO::Handle"),
            ("inline", "[Exn | IO]() -> IO::Handle"),
            ("directory", "[Exn | IO]() -> DirHandle"),
            ("$handle", "DirHandle"),
        ],
    );
}

#[test]
fn insertion_respects_open_spreads_and_reference_slots() {
    expect(
        r#"
        my @xs=(1); push @xs, @ARGV; my $optional=$xs[1];
        my @ys=(1); unshift @ys, 'x', 'y'; my $first=shift @ys; my $last=pop @ys;
        my @zs=(1); push @zs, [2,3]; my $pair=pop @zs;
    "#,
        &[
            ("$optional", "Int | Str | Undef"),
            ("$first", "Str"),
            ("$last", "Int"),
            ("$pair", "TupleRef<Int, Int>"),
        ],
    );
}

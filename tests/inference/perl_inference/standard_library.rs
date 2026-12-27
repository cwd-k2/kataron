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

use kataron::Workspace;

fn check(source: &str) -> kataron::Report {
    let mut w = Workspace::default();
    w.insert("test", source.into());
    w.analyze().remove("test").unwrap()
}
fn has(r: &kataron::Report, name: &str, ty: &str) {
    let s = r
        .symbols()
        .iter()
        .find(|s| s.declaration && s.name == name)
        .unwrap();
    assert_eq!(s.notation(), ty, "{name}");
}
#[test]
fn scoped_returns_exceptions_and_effects() {
    let r = check(
        r#"
sub ok { my $x=eval { return 42; }; return 'x'; }
sub caught { my $d=eval {die 'dead'}; my @empty=eval {die 'dead'}; return 1; }
sub side { my $s=eval { print 1; die 'bad' }; return 4; }
sub sorted { my @r=sort {return 1} (1,2); return 'x'; }
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for (k, t) in [
        ("ok", "[Pure]() -> Str"),
        ("$x", "Int"),
        ("caught", "[Pure]() -> Int"),
        ("$d", "Undef"),
        ("@empty", "Tuple<>"),
        ("side", "[IO]() -> Int"),
        ("sorted", "[Pure]() -> Str"),
    ] {
        has(&r, k, t);
    }
    let r = check("sub dynamic { my ($src)=@_; my $val=eval $src; eval { my $x: Int = 's'; 3 }; }");
    assert_eq!(r.issues().len(), 2, "{:?}", r.issues());
    assert!(r.issues().iter().any(|i| i.code == "TypeMismatch"));
    assert!(
        r.issues()
            .iter()
            .any(|i| i.code == "Unchecked" && i.message.contains("eval"))
    );
}
#[test]
fn splice_and_slice_respect_context_and_update_storage() {
    let r = check(
        r#"
my @a=(1,'s',3,4); my ($s,$t)=splice(@a,-3,-1,'d');
my $last=splice(@a,0,2); my $p=$a[0];
my %h=(a=>2,b=>'x'); my ($k,$l)=@h{'b','a'};
my @b=(1,'hi'); @b[-1,0]=(1,'x'); my ($r,$q)=@b[-1,0];
my $empty=splice(@b,1,0);
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for (k, t) in [
        ("$s", "Str"),
        ("$t", "Int"),
        ("$last", "Str"),
        ("$p", "Int"),
        ("$k", "Str"),
        ("$l", "Int"),
        ("$r", "Int"),
        ("$q", "Str"),
        ("$empty", "Undef"),
    ] {
        has(&r, k, t);
    }
    let r = check("sub numbers($a: ArrayRef<Int>){splice(@$a,0,1,'bad'); @$a[0,1]=(1,'wrong');}");
    assert_eq!(r.issues().len(), 2, "{:?}", r.issues());
    assert!(r.issues().iter().all(|i| i.code == "TypeMismatch"));
}
#[test]
fn conditional_input_evidence_expires_at_writes() {
    let r = check(
        r#"
sub idx {my ($item)=@_; if(ref $item eq 'ARRAY'){my $ar=$item;}
elsif($item=~/^-?\d+$/){my $num=$item; return $item+1;}return $item;}
sub changing {my ($v)=@_; return unless $v =~ /^-?\d+$/;my $n=$v+1; $v='bad'; return $v+1;}
"#,
    );
    has(&r, "$item", "Unchecked");
    has(&r, "$ar", "ArrayRef<Unchecked>");
    has(&r, "$num", "Num | Str");
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].code, "TypeMismatch");
    assert!(r.issues()[0].message.contains("got Str"));
}
#[test]
fn iteration_carries_shapes_and_consumes_length_evidence() {
    let r = check(
        r#"
my @runs = (undef);
for(my $i=0;$i<10;$i++){ if($runs[0]) {my $k = $runs[0][1] + 1} else {unshift @runs, [$i,1]} }
for my $r (@runs) {my $c = $r->[0] + 1 if $r;}
my @a=split /,/, 'a,b';my @b=split /,/, 'b';
while(@a>@b){my $ok=pop @a;my $maybe=pop @a;}
if(@a>=@b){my $equal=pop @a;}
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for (k, t) in [
        ("$k", "Int"),
        ("$r", "TupleRef<Int, Int> | Undef"),
        ("$ok", "Str"),
        ("$maybe", "Str | Undef"),
        ("$equal", "Str | Undef"),
    ] {
        has(&r, k, t);
    }
}
#[test]
fn edits_and_receiver_identity() {
    let r = check(
        r#"
package Chain;
sub new {my $class=shift;bless +{},$class}
sub bump {my $self=shift; $self->{hits}=1;return $self;}
sub count{ return 42; }
package main;my $count=Chain->new->bump->count;
my $text='a';my $ch=chomp $text;my $tr=$text =~ tr/a/b/;my $copy=$text =~ tr/a/b/r;
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for (k, t) in [
        ("$count", "Int"),
        ("$ch", "Int"),
        ("$tr", "Int"),
        ("$copy", "Str"),
    ] {
        has(&r, k, t);
    }
}

#[test]
fn each_removal_consumes_exactly_one_unit_of_the_length_bound() {
    let r = check(
        r#"
 my @items=split /,/, 'a,b';
 if(@items >= 2) {
 my $first=shift @items;
 my $last=pop @items;
 my $missing=pop @items;
 }
 "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    has(&r, "$first", "Str");
    has(&r, "$last", "Str");
    has(&r, "$missing", "Str | Undef");
}

#[test]
fn shared_blocks_keep_input_demands_but_closures_own_arguments_and_effects() {
    let report = check(
        r#"
sub nested {
    my ($x) = @_;
    my $factory = sub { print 'deferred'; return 8; };
    my $caught = eval { my $z = $x + 1; return $z; };
    return 'outer';
}
sub separated {
    my $x = shift;
    my $callback = sub { my $nested = shift; return $nested + 2 };
    return $x;
}
my $s = separated('a');
"#,
    );
    assert!(report.issues().is_empty(), "{:?}", report.issues());
    has(&report, "nested", "[Pure](Num) -> Str");
    has(&report, "$factory", "[IO](...) -> Int");
    has(&report, "$caught", "Num");
    has(&report, "$callback", "[Pure](...) -> Num");
    has(&report, "$s", "Str");
}

#[test]
fn captured_writes_use_one_invalidation_policy_across_operations() {
    for write in [
        r#"$x = "new""#,
        r#"($x) = ("new")"#,
        "chomp $x",
        r#"GetOptions("value=s"=>\$x)"#,
    ] {
        let r = check(&format!(
            r#"use Getopt::Long;
            my $x = 1;
            my $cb = sub {{ {write} }};
            my $before = $x;
            $cb->();
            my $after = $x;
            my $bad: Int = $after;"#
        ));
        has(&r, "$before", "Int");
        has(&r, "$after", "Int | Str");
        assert!(
            r.issues().iter().any(|d| d.code == "TypeMismatch"),
            "{write}: {:?}",
            r.issues()
        );
    }
}

#[test]
fn list_blocks_follow_the_import_and_preserve_context() {
    let r = check(
        r#"
use List::Util qw(first any all none notall);
my @numbers=(1,2);
my $port=first { $_ > 100 } @numbers;
if (defined $port) { my $hit=$port; }
my $empty=first { 1 } ();
my $word=first { length $_ } qw(a b);
my @miss=first { 0 } ();
my $one=any { $_ } @numbers;
my $two=all { $_ } @numbers;
my $three=none { $_ } @numbers;
my $four=notall { $_ } @numbers;
sub logged { my $p=first { print $_; return 0 } (1,2); return "done" }
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for (name, ty) in [
        ("$port", "Int | Undef"),
        ("$hit", "Int"),
        ("$empty", "Undef"),
        ("$word", "Str | Undef"),
        ("@miss", "Tuple<Undef>"),
        ("logged", "[IO]() -> Str"),
    ] {
        has(&r, name, ty);
    }
    for name in ["$one", "$two", "$three", "$four"] {
        has(&r, name, "Bool");
    }
    for import in ["", "use List::Util ();"] {
        has(
            &check(&format!("{import} my $missing=first {{ 1 }} (1,2);")),
            "$missing",
            "Unchecked",
        );
    }
}

#[test]
fn list_blocks_track_aliases_even_on_an_early_return() {
    let r = check(
        r#"
use List::Util qw(first);
my @n=(1,2);
my $x=first {$_='oops'; return 1} $n[0];
my $bad=$n[0];
my $good=$n[1];
my $s=+{key=>2};
my $v=first {$_='oops';1} $s->{key};
my $k=$s->{key};
my @a=(1,2);
my @f=map { $_="bad"; $_ } @a;
my $after_map=$a[1];
my @b=(1,2);
my @g=grep { $_="bad"; 1 } @b;
my $after_grep=$b[0];
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    has(&r, "$x", "Int | Str | Undef");
    has(&r, "$good", "Int");
    for name in ["$bad", "$k", "$after_map", "$after_grep"] {
        has(&r, name, "Int | Str");
    }
}

#[test]
fn aliased_callback_requires_effect_and_storage_evidence() {
    let r = check(
        r#"
use List::Util qw(first any);
sub ok[Pure]($p: Int | Undef): Int {return 0 unless defined $p; my $found=first {$_} $p; return $p}
sub write[Pure]($p: Int | Undef): Int {return 0 unless defined $p; my $found=first {$_=undef; return 1} $p; return $p}
sub unknown[Pure]() {my $v=any { mystery() } (1,2);1}
sub invalid($ns: ArrayRef<Int>){my $x=first {$_="bad";1} @$ns;1}
"#,
    );
    assert_eq!(
        r.issues().iter().map(|i| i.code).collect::<Vec<_>>(),
        [
            "EffectMismatch",
            "TypeMismatch",
            "Unproven",
            "Unchecked",
            "TypeMismatch"
        ],
        "{:?}",
        r.issues()
    );
}

#[test]
fn callback_stores_survive_exiting_branches_but_require_a_possible_invocation() {
    let r = check(
        r#"
use List::Util qw(first any);
my $n=1;
my $f=first { my $i=any {$_} qw(a b); my $outer=$_; 1 } $n;
my $a=first { if ($_) { $n="oops";return 1 } 0 } (1,2);
my $changed=$n;
my $k=42;
my $empty=first { $k="oops";1 } ();
my $unchanged=$k;
my $v=first { $_="bad";return 1 } (my $item=42);
my $later=$item;
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    has(&r, "$outer", "Int");
    has(&r, "$changed", "Int | Str");
    has(&r, "$unchanged", "Int");
    has(&r, "$later", "Int | Str");
}

#[test]
fn count_and_last_index_share_a_bound_until_storage_changes() {
    for guard in [
        "@x >= 2",
        "scalar(@x) > 1",
        "2 <= scalar @x",
        "$#x >= 1",
        "1 == $#x",
        "0 < $#x",
        "scalar(@x) == 2",
    ] {
        let r = check(&format!(
            "sub probe(@x: Int) {{ return 0 unless {guard}; my $ok=$x[1]; my $next=$x[2]; shift @x; my $later=$x[1]; }}"
        ));
        assert!(r.issues().is_empty(), "{guard}: {:?}", r.issues());
        has(&r, "$ok", "Int");
        has(&r, "$next", "Int | Undef");
        has(&r, "$later", "Int | Undef");
    }
    let r = check(
        r#"
sub read_pair($r: ArrayRef<Int>) {
    my $alias = $r;
    return 0 if $#$r < 1;
    my $second = $r->[1];
    shift @$alias;
    my $after = $r->[1];
}
sub empty(@xs: Int) {
    if ($#xs) { my $maybe=$xs[0]; }
    if (scalar @xs) { my $first=$xs[0]; }
}
sub nullable(@xs: Int | Undef) {
    return 0 if $#xs < 0;
    my $still_optional = $xs[0];
}
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    has(&r, "$second", "Int");
    has(&r, "$after", "Int | Undef");
    has(&r, "$maybe", "Int | Undef");
    has(&r, "$first", "Int");
    has(&r, "$still_optional", "Int | Undef");
}

#[test]
fn a_caught_exit_retains_alias_writes_before_success_restores_the_record() {
    let source = r#"
def User: Type = +{ name: Str | Undef };
sub load[Pure]($user: User, $fail: Int): Str {
    return '' unless defined $user->{name};
    my $alias = $user;
    eval {
        $alias->{name} = undef;
        die 'missing' if $fail;
        $alias->{name} = 'ready';
    };
    my $after = $user->{name};
    return $after;
}
"#;
    let r = check(source);
    has(&r, "$after", "Str | Undef");
    for code in ["TypeMismatch", "EffectMismatch"] {
        assert!(
            r.issues().iter().any(|i| i.code == code),
            "{:?}",
            r.issues()
        );
    }
    let source = source.replace("[Pure]", "[State]");
    for exit in ["die 'missing'", "return 0", "eval { die 'x' }; die 'outer'"] {
        let fixed = source
            .replace("die 'missing'", exit)
            .replace("return $after;", "return $after // 'unknown';");
        let r = check(&fixed);
        has(&r, "$after", "Str | Undef");
        assert!(r.issues().is_empty(), "{:?}", r.issues());
    }
    let after = source.replace("die 'missing' if $fail;", "");
    let r = check(&after);
    has(&r, "$after", "Str");
    assert!(r.issues().is_empty(), "{:?}", r.issues());
}

#[test]
fn new_storage_detaches_old_aliases_but_keeps_the_declared_bound() {
    let source = r#"
def Row: Type = +{ name: Str | Undef };
sub local_only[Pure]($row: Row): Str {
    $row = +{ name => 'fresh' };
    $row->{name} = 'local';
    return $row->{name};
}
sub old_alias[State]($row: Row): Str {
    my $old = $row;
    $row = +{ name => 'fresh' };
    $row->{name} = 'local';
    $old->{name} = undef;
    return $row->{name};
}
"#;
    let r = check(source);
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    let bad = check(&source.replace("[State]", "[Pure]"));
    assert!(bad.issues().iter().any(|i| i.code == "EffectMismatch"));
    let bad = check(&source.replace("$row->{name} = 'local';", "my $a = $row; $a->{name} = [];"));
    assert!(bad.issues().iter().any(|i| i.code == "TypeMismatch"));
}

#[test]
fn a_short_circuit_test_describes_the_value_before_the_right_operand() {
    for (condition, branch) in [
        ("ref $value && ($value = $other)", "if"),
        ("!ref $value || !($value = $other)", "unless"),
        ("ref $value && ($value = $other) && defined $value", "if"),
    ] {
        let mut ws = kataron::Workspace::default();
        ws.insert(
            "rebind.pl",
            format!(
                r#"
my $value = shift ? +{{ n => 1 }} : 'old';
my $other = shift ? +{{ n => 2 }} : 'new';
{branch} ({condition}) {{ my $bad = $value->{{n}}; }}
"#
            ),
        );
        let report = ws.analyze().remove("rebind.pl").unwrap();
        assert!(
            report.issues().iter().any(|d| d.code == "TypeMismatch"),
            "{branch} {condition}: {:?}",
            report.issues()
        );
    }
}

#[test]
fn splice_boundaries_match_perl_for_both_sequences() {
    // Distinct values stand for the four types. Ask Perl to perform the
    // edits, including empty removals when a negative length overshoots.
    let run = std::process::Command::new("perl")
        .args([
            "-e",
            r#"
            sub shape {
                return 'Tuple<' . join(', ', map {
                    ref ? '+{ id: Int }' : $_ eq 'z' ? 'Str' : $_ eq '1' ? 'Int' : 'Num'
                } @_) . '>';
            }
            for my $i (-3..4) {
                for my $n (-4..4) {
                    my @xs = (1, 'z', +{id => 2});
                    my @gone = splice(@xs, $i, $n, 3.5);
                    print join("\t", $i, $n, shape(@gone), shape(@xs)), "\n";
                }
            }
        "#,
        ])
        .output()
        .unwrap();
    assert!(run.status.success(), "{run:?}");
    let oracle = String::from_utf8(run.stdout).unwrap();
    assert_eq!(oracle.lines().count(), 72);
    for line in oracle.lines() {
        let mut fields = line.split('\t');
        let [offset, count, gone, remaining] = std::array::from_fn(|_| fields.next().unwrap());
        let r = check(&format!(
            "my @xs = (1,'z',+{{id=>2}}); my @gone = splice(@xs,{offset},{count},3.5); my @rest = @xs;"
        ));
        assert!(r.issues().is_empty(), "{line}: {:?}", r.issues());
        has(&r, "@gone", gone);
        has(&r, "@rest", remaining);
    }
}

#[test]
fn shared_paths_cover_perl_values_after_each_possible_exit() {
    // Cross loop trip counts with two directions of sharing and three kinds
    // of leaf changes. Execute only these generated programs, outside analysis.
    let mut programs = vec![];
    for trips in 0..=3 {
        for exit in ["", "next;", "last;"] {
            for store in [
                "$cursor->{v}='new';",
                "$cursor->{v}=undef;",
                "delete $cursor->{v};",
            ] {
                for (copy, read) in [
                    ("my $cursor=$a;", "$p->{kid}{v}"),
                    ("my $cursor=$q->{kid};", "$b->{v}"),
                ] {
                    programs.push(format!(
                        "my $a=+{{v=>1}}; my $b=+{{v=>2}}; my $p=+{{kid=>$b}}; my $q=+{{kid=>$a}}; \
                        {copy} for (1..{trips}) {{ {store} $cursor=$b; {exit} }} my $seen={read};"
                    ));
                }
            }
        }
    }
    let script = programs.iter().map(|s| format!(
        "{{ {s} print !defined($seen) ? \"Undef\\n\" : $seen eq 'new' ? \"Str\\n\" : \"Int\\n\"; }}\n"
    )).collect::<String>();
    let run = std::process::Command::new("perl")
        .args(["-we", &script])
        .output()
        .unwrap();
    assert!(run.status.success() && run.stderr.is_empty(), "{run:?}");
    let results = String::from_utf8(run.stdout).unwrap();
    assert_eq!(results.lines().count(), programs.len());
    for (source, actual) in programs.iter().zip(results.lines()) {
        let r = check(source);
        assert!(r.issues().is_empty(), "{source}: {:?}", r.issues());
        let ty = r
            .symbols()
            .iter()
            .find(|s| s.declaration && s.name == "$seen")
            .unwrap()
            .notation();
        assert!(
            ty.split(" | ").any(|t| t == actual),
            "{source}: expected coverage of {actual}, got {ty}"
        );
        if source.contains("last;") {
            assert_eq!(ty, "Int", "{source}");
        }
    }
}

#[test]
fn shared_paths_keep_each_contract_and_sibling() {
    for source in [
        "my $x: +{v:Int}=+{v=>1}; my $p=+{kid=>$x}; $p->{kid}{v}='bad';",
        "my $x=+{v=>1}; my $p: +{kid:+{v:Int}}=+{kid=>$x}; $x->{v}='bad';",
        "my $x: +{v:Int}=+{v=>1}; my $p=+{kid=>$x}; delete $p->{kid}{v};",
    ] {
        let report = check(source);
        assert!(
            report.issues().iter().any(|d| d.code == "TypeMismatch"),
            "{source}: {:?}",
            report.issues()
        );
    }
    let r = check(
        r#"
        my $x=+{v=>1}; my $y=+{v=>2};
        my $p=+{kid=>+{leaf=>$x}, label=>'left'};
        my $q=+{kid=>$x, label=>7};
        my $a=$p->{kid};
        $a->{leaf}{v}='changed';
        my $shared=$q->{kid}{v};
        my $label=$q->{label};
        my $chosen=@ARGV ? $q->{kid} : $y;
        $chosen->{v}=undef;
        my $maybe=$x->{v};
        $x=+{v=>3};
        $q->{kid}{v}='again';
        my $fresh=$x->{v};
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    has(&r, "$label", "Int");
    has(&r, "$shared", "Int | Str");
    has(&r, "$maybe", "Int | Str | Undef");
    has(&r, "$fresh", "Int");
}

#[test]
fn loop_head_tracks_delayed_copies_and_reads_before_the_write() {
    let r = check(
        r#"
        my $x=+{v=>1}; my $y=+{v=>2}; my $a=$x; my $b=$x;
        for (1..3) { my $early=$a->{v}; $a->{v}='changed'; $a=$b; $b=$y; }
        my $later=$y->{v};
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    has(&r, "$early", "Int | Str");
    has(&r, "$later", "Int | Str");
}

#[test]
fn caught_path_edits_restore_the_fresh_judgment() {
    let path = "shared.pl";
    let mut w = Workspace::default();
    let mut state = w.snapshot();
    for (source, rejects) in [
        ("", false),
        ("$p->{kid}=$y; die 'fail';", true),
        ("$p->{kid}=$y; die 'fail' if @ARGV; $p->{kid}=$x;", true),
        ("$p->{kid}=$x; die 'fail';", false),
        ("", false),
    ] {
        w.insert(path,format!("my $x=+{{v=>1}}; my $y=+{{v=>2}}; my $p=+{{kid=>$x}}; eval {{ {source} 1 }}; $p->{{kid}}{{v}}='changed'; my $seen: Int=$y->{{v}};"));
        state.update(&w, path);
        assert_eq!(state.reports(), &w.analyze());
        let issues = state.reports()[path].issues();
        assert_eq!(
            issues.iter().map(|d| d.code).collect::<Vec<_>>(),
            if rejects {
                vec!["TypeMismatch"]
            } else {
                vec![]
            },
            "{source}: {issues:?}"
        );
    }
}

#[test]
fn exceptional_calls_retain_shared_writes_and_their_effects() {
    let report = check(
        r#"
        sub stop { die 'stop' }
        my $x=+{v=>1}; my $y=+{v=>2}; my $p=+{kid=>$x};
        eval { $p->{kid}=$y; stop(); $p->{kid}=$x; };
        $p->{kid}{v}='bad';
        my $after=$y->{v};
        sub change[Pure]($input: +{v:Int}): Int {
            my $box=+{entry=>$input}; $box->{entry}{v}=5; return 1;
        }
    "#,
    );
    has(&report, "$after", "Int | Str");
    assert_eq!(
        report.issues().iter().map(|i| i.code).collect::<Vec<_>>(),
        ["EffectMismatch"],
        "{:?}",
        report.issues()
    );
}

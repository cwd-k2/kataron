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
sub new {my $class=shift;bless {},$class}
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

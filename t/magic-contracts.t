use v5.40;
use Test::More;
use Config;
use Kataron -runtime;

# Return dispatch must use the result mark, even with loops and eval frames.
sub within :T(Int -> Int) ($n) {
    for (10, 11, 12) { return $n ? 42 : 'wrong' if $_ == 11 }
    0
}
sub evaluate :T(-> Int) () { my $s = eval { return 'foo' }; length($s) }
sub empty :T(Int -> Undef) ($x) { return if $x; undef }
sub pair :T(Int -> Int) ($x) { return (4,5) if $x; 0 }
sub discard :T(Int -> Void) ($x) { return (4,5) if $x; 7 }
sub fallible :T(Int -> Int) ($x) { return 'bad' if $x; 'bad' }
sub jump :T(Int -> Int) ($x) { goto OUT; OUT: $x }
for (\&within, \&evaluate, \&empty, \&pair, \&discard, \&fallible) {
    ok Kataron::Magic::native($_), 'eligible control flow';
}
ok !Kataron::Magic::native(\&jump), 'non-local jump uses wrapper';
is_deeply [within(1)], [42], 'loop temporaries excluded';
eval { my @x = within(0) };
like $@, qr/return expected Int/;
is evaluate(),3,'eval has its own return boundary';
is scalar empty(1), undef;
eval { my @x = empty(1) };
like $@, qr/expected one result/;
is scalar pair(1),5;
eval { my @x = pair(1) };
like $@, qr/expected one result/;
for (0,1) {
    is_deeply [discard($_)], [];
    is scalar discard($_), undef;
    eval {fallible($_)};
    is $@, '', 'void caller discards the return';
    eval { my $x=fallible($_) };
    like $@, qr/return expected Int/;
}

# Equality is per invocation and nominal brands participate.
newtype Id = Int;
newtype Other = Int;
sub choose :T(a, a -> a) ($a,$b) { return $a if defined $a; $b }
sub recursive :T(a, Int -> a) ($x,$depth) {
    if ($depth) {
        my $v = recursive(12,0);
        eval { my $bad = choose(42,'oops') };
        my $local :T(a) = $x;
        return $local;
    }
    $x
}
sub fail_local :T(a -> a) ($x) { my $local :T(a) = 9; $local }
sub wrong_result :T(a -> a) ($x) { return 1 if defined $x; $x }
sub make ($n) { return sub :T(a, a -> a) ($x,$y) { return $x if $n; $y } }
my ($left,$right) = (make(1),make(0));
for (\&choose, \&recursive, \&fail_local, \&wrong_result, $left, $right) {
    ok Kataron::Magic::native($_), 'generic contract is on the CV';
}
is $left->(1,2),1;
is $right->('first','last'),'last';
is recursive('text',1),'text','inner failure restores outer type bindings';
is Id::unwrap(recursive(Id(7),1)),7;
eval { choose(Id(7), Other(7)) };
like $@, qr/argument 2 expected var/;
eval { $right->(1,'text') };
like $@, qr/argument 2 expected var/;
eval { fail_local('text') };
like $@, qr/assignment expected var/;
eval { my $v = wrong_result('text') };
like $@, qr/return expected var/;
is $Kataron::Runtime::current, undef, 'no spilled bindings';
is $Kataron::Runtime::parameters, undef, 'no spilled parameter names';

type Packet(a) = {items: [a], info?: {notes: [Str]}};
data Option(a) = Yes(a) | No;
refine Positive = Int where sub ($x) { $x > 0 };
sub head :T(Packet(a) -> a) ($p) { return $p->{items}[0] }
sub payload :T(Option(Int) -> Option(Int)) ($o) { return $o }
sub lookup :T({Int} -> Int) ($m) { $m->{k} }
sub union :T([Int] | Str -> Int) ($x) { 1 }
sub rollback :T([a] | [Any], a -> a) ($xs,$x) { $x }
sub open_row :T({x: Int, ..r} -> {x: Int, ..r}) ($v) { return +{x=>1} }
sub refined :T(Positive -> Positive) ($n) { return $n - 1 if $n; 1 }
sub apply :T((Int -> Int), Int -> Int) ($f,$x) { return $f->($x) }
for (\&head,\&payload,\&lookup,\&union,\&rollback,\&open_row,\&refined,\&apply) {
    ok Kataron::Magic::native($_), 'compound contract is on the CV';
}
is head({items=>['a','b']}),'a';
is Id::unwrap(head({items=>[Id(33)], info=>{notes=>['ok']}})),33;
for my $bad ({}, {items=>[1,'s']}, {items=>[1],info=>{notes=>[[]]}}) {
    eval { head($bad) };
    like $@, qr/argument 1 expected record/;
}
is lookup({k=>12}),12;
eval { lookup({k=>12,other=>'bad'}) };
like $@, qr/expected hash/;
is_deeply payload(Yes(1)),Yes(1);
eval { payload(Yes('bad')) };
like $@, qr/expected data/;
is union([1]),1;
eval { union(['bad']) };
like $@, qr/expected union/;
is rollback([1,'text'],'later'),'later','failed union arm rolls back generic variables';
eval { my $v=open_row({x=>1,y=>42}) };
like $@, qr/return expected record/;
eval { my $v=refined(1) };
like $@, qr/return expected main::Positive/;
is apply(sub ($n) { $n+1 }, 41),42;
eval { apply({},1) };
like $@, qr/expected CODE/;

# User Perl can change the surrounding data during nested validation.
my $tree;
refine Pruned = Int where sub ($x) { delete $tree->{rows}; $x > 0 };
sub inspect_rows :T({rows: [Pruned]} -> Int) ($v) { 1 }
$tree = {rows => [1, -1]};
eval { inspect_rows($tree) };
like $@, qr/argument 1 expected record/, 'predicate cannot free the array being visited';
ok !exists $tree->{rows};

my $source;
refine Rewrite = Int where sub ($x) { $source = 'changed'; $x > 0 };
sub snapshot :T(Int -> Rewrite) ($early) { return $source if $early; $source }
for (0, 1) {
    $source = 42;
    is scalar snapshot($_), 42, 'return the value the predicate checked';
    is $source, 'changed', 'the predicate changed the original slot';
}

package Local::List {
    sub TIEARRAY { bless {values => [42, 'bad']}, shift }
    sub FETCHSIZE { scalar $_[0]{values}->@* }
    sub FETCH { $_[0]{values}[$_[1]] }
}
tie my @tied, 'Local::List';
eval { head({items => \@tied}) };
like $@, qr/argument 1 expected record/, 'tied array shares the generic bindings';

# The proof uses executable ops and pad identities, never source spelling.
sub exact :T(Int -> Int) ($n) {return $n}
sub same :T(a -> a) ($x) {$x}
sub literal :T(-> Int) () { 42 }
sub wrong_constant :T(-> Int) () { 'bad' }
sub replaced :T(Int -> Int) ($n) { $n='bad'; return $n }
sub altered :T([Int] -> [Int]) ($r) { push @$r,'bad'; $r }
sub other_pad :T(Int -> Int) ($n) { my $m='bad'; $m }
is Kataron::Magic::elision(\&exact),'parameter';
is Kataron::Magic::elision(\&same),'parameter';
is Kataron::Magic::elision(\&literal),'constant';
is literal(),42;
eval { exact('bad') };
like $@,qr/argument 1 expected Int/, 'the entry check remains';
eval { same() };
like $@,qr/Too few arguments/, 'Perl still checks arity';
for (\&wrong_constant,\&replaced,\&altered,\&other_pad,\&fallible,\&head) {
    is Kataron::Magic::elision($_),undef,'insufficient evidence retains the check';
}
eval { my $v = wrong_constant() };
like $@,qr/return expected Int/;
eval { my $v = replaced(1) };
like $@,qr/return expected Int/;
eval { my $v = altered([1]) };
like $@,qr/return expected array/;
eval { my $v = other_pad(2) };
like $@,qr/return expected Int/;
SKIP: {
    skip 'ithreads unavailable', 1 unless $Config{useithreads};
    require threads;
    is threads->create(sub { $left->(recursive('child',1),'other') })->join(), 'child';
}
done_testing;

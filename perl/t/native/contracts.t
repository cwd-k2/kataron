use lib 't/lib';
use KataronTest::Native qw(--runtime-only);
use v5.40;
use Test::More;
use Config;
use Kataron;

# Return dispatch must use the result mark, even with loops and eval frames.
sub within($n: Int): Int {
    for (10, 11, 12) { return $n ? 42 : 'wrong' if $_ == 11 }
    0
}
sub evaluate(): Int { my $s = eval { return 'foo' }; length($s) }
sub empty($x: Int): Undef { return if $x; undef }
sub pair($x: Int): Int { return (4,5) if $x; 0 }
sub discard($x: Int): Void { return (4,5) if $x; 7 }
sub fallible($x: Int): Int { return 'bad' if $x; 'bad' }
sub jump($x: Int): Int { goto OUT; OUT: $x }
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
package Id {
    def __PACKAGE__: Type;
}
BEGIN { Kataron::Runtime::scalar_variant('main::Id', 'Int') }
package Other {
    def __PACKAGE__: Type;
}
BEGIN { Kataron::Runtime::scalar_variant('main::Other', 'Int') }
sub choose<a: Type>($a: a, $b: a): a { return $a if defined $a; $b }
sub recursive<a: Type>($x: a, $depth: Int): a {
    if ($depth) {
        my $v = recursive(12,0);
        eval { my $bad = choose(42,'oops') };
        my $local: a = $x;
        return $local;
    }
    $x
}
sub fail_local<a: Type>($x: a): a { my $local: a = 9; $local }
sub wrong_result<a: Type>($x: a): a { return 1 if defined $x; $x }
sub make ($n) { return sub<a: Type>($x: a, $y: a): a { return $x if $n; $y } }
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

def Packet<a: Type>: Type = +{ items: ArrayRef<a>, info?: +{ notes: ArrayRef<Str> } };
package Yes {
    def __PACKAGE__<T: Type>: Type { value: T }
    sub value($self): T { $self->{value} }
}
sub Yes<T: Type>($v: T): Yes<T> { bless +{value => $v}, 'Yes' }
package No {
    def __PACKAGE__: Type;
}
sub No(): No { bless +{}, 'No' }
def Option<T: Type>: Type = Yes<T> | No;
def Positive: Type = Int { $_ > 0 };
sub head<a: Type>($p: Packet<a>): a { return $p->{items}[0] }
sub payload($o: Option<Int>): Option<Int> { return $o }
sub lookup($m: HashRef<Int>): Int { $m->{k} }
sub union($x: ArrayRef<Int> | Str): Int { 1 }
sub rollback<a: Type>($xs: ArrayRef<a> | ArrayRef<Any>, $x: a): a { $x }
sub open_row<r: Row>($v: +{ x: Int, ..r }): +{ x: Int, ..r } { return +{x=>1} }
sub refined($n: Positive): Positive { return $n - 1 if $n; 1 }
sub apply($f: (Int) -> Int, $x: Int): Int { return $f->($x) }
for (\&head,\&payload,\&lookup,\&union,\&rollback,\&open_row) {
    ok Kataron::Magic::native($_), 'compound contract is on the CV';
}
is head(+{items=>['a','b']}),'a';
is Id::unwrap(head(+{items=>[Id(33)], info=>+{notes=>['ok']}})),33;
for my $bad (+{}, +{items=>[1,'s']}, +{items=>[1],info=>+{notes=>[[]]}}) {
    eval { head($bad) };
    like $@, qr/argument 1 expected record/;
}
is lookup(+{k=>12}),12;
eval { lookup(+{k=>12,other=>'bad'}) };
like $@, qr/expected hash/;
is_deeply payload(Yes(1)),Yes(1);
eval { payload(Yes('bad')) };
like $@, qr/expected union/;
is union([1]),1;
eval { union(['bad']) };
like $@, qr/expected union/;
is rollback([1,'text'],'later'),'later','failed union arm rolls back generic variables';
eval { my $v=open_row(+{x=>1,y=>42}) };
like $@, qr/return expected record/;
eval { my $v=refined(1) };
like $@, qr/return expected/;
is apply(sub ($n) { $n+1 }, 41),42;
eval { apply(+{},1) };
like $@, qr/expected CODE/;

# User Perl can change the surrounding data during nested validation.
my $tree;
def Pruned: Type = Int { delete $tree->{rows}; $_ > 0 };
sub inspect_rows($v: +{ rows: ArrayRef<Pruned> }): Int { 1 }
$tree = +{rows => [1, -1]};
eval { inspect_rows($tree) };
like $@, qr/argument 1 expected record/, 'predicate cannot free the array being visited';
ok !exists $tree->{rows};

my $source;
def Rewrite: Type = Int { $source = 'changed'; $_ > 0 };
sub snapshot($early: Int): Rewrite { return $source if $early; $source }
for (0, 1) {
    $source = 42;
    is scalar snapshot($_), 42, 'return the value the predicate checked';
    is $source, 'changed', 'the predicate changed the original slot';
}

package Local::List {
    sub TIEARRAY { bless +{values => [42, 'bad']}, shift }
    sub FETCHSIZE { scalar $_[0]{values}->@* }
    sub FETCH { $_[0]{values}[$_[1]] }
}
tie my @tied, 'Local::List';
eval { head(+{items => \@tied}) };
like $@, qr/argument 1 expected record/, 'tied array shares the generic bindings';

is Kataron::Magic::elision(\&fallible), undef, 'invalid branches keep the exit check';
is Kataron::Magic::elision(\&head), undef, 'composite reads keep the exit check';
SKIP: {
    skip 'ithreads unavailable', 1 unless $Config{useithreads};
    require threads;
    is threads->create(sub { $left->(recursive('child',1),'other') })->join(), 'child';
}
done_testing;

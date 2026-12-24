use v5.40;
use Test::More;
use B ();
BEGIN {
    $ENV{KATARON_CHECK_BIN} //= 'target/debug/kataron-check';
    plan skip_all => 'build kataron-check for the CHECK integration test'
        unless -x $ENV{KATARON_CHECK_BIN};
}
use Kataron -check, -runtime;

# Count real ties without adding an observation or escaping a variable in
# the function being optimized.
my $ties;
BEGIN {
    no warnings 'redefine';
    my $tie = \&Kataron::Runtime::Scalar::TIESCALAR;
    *Kataron::Runtime::Scalar::TIESCALAR = sub { ++$ties; goto &$tie };
}

sub scale :T(Int -> Num) ($n) {
    my $x :T(Num) = $n;
    my $factor = 3;
    $x = $x * $factor;
    return $x
}
sub copy_pair :T(Int, Int -> Int) ($a, $b) {
    my $x :T(Int) = $a;
    my $y :T(Int) = $b;
    $x = $y;
    $x
}
sub isolated :T(Int -> Int) ($n) { my $v :T(Int) = $n; $v }
sub fixed :T(-> Int) () { my $x :T(Int) = 42; $x }
sub flag :T(Int -> Bool) ($n) { my $v :T(Bool) = $n > 0; $v }
sub size_of :T(Str -> Int) ($s) { my $n :T(Int) = length $s; $n }
sub plain :T(Int -> Int) ($n) { my $v = $n; $v }
sub twice :T(Int -> Num) ($n) { my $x :T(Num) = $n; $x * 2 }

BEGIN {
    is scale(4), 12, 'before CHECK the source still runs';
    is $ties, 1, 'before CHECK uses tie';
    is_deeply Kataron::Magic::pads(\&scale), [];
}
CHECK {
    my $shape = 'Int Int Int : p0 my $x T(Int) ; p1 my $y T(Int) ; l1 set l0 ; l0';
    my $pads = [{name=>'$x'}, {name=>'$y'}];
    for my $wrong ($shape =~ s/l1 set/l0 set/r, $shape =~ s/set l0/set l1/r,
                   $shape =~ s/; l0$/; l1/r, $shape =~ s/\$y T\(Int\)/\$y T(Num)/r) {
        ok !Kataron::Magic::_apply_proof(\&copy_pair, 'main::copy_pair', $wrong, $pads),
            'mismatched read, destination, result or annotation rejected';
    }
    ok !Kataron::Magic::_apply_proof(\&copy_pair, 'main::copy_pair', $shape, [reverse @$pads]),
        'PADNAME must match the declaration';
    is copy_pair(4, 8), 8;
    is $ties, 3, 'a late mismatch leaves both declarations tied';

    my $record = { name => '$v', inferred => 'Int', declared => 'Int', start => 1 };
    ok Kataron::Magic::_apply_proof(\&isolated, 'main::isolated',
        'Int Int : p0 my $v T(Int) ; l0', [$record]), 'complete lexical witness matches';
    ok !exists $record->{slot}, 'matching does not mutate input records';
    $record->{name} = 'changed';
    is Kataron::Magic::pads(\&isolated)->[0]{name}, '$v', 'the CV owns its snapshot';
}

my $map = Kataron::Magic::pads(\&scale);
my @names = (B::svref_2object(\&scale)->PADLIST->ARRAY)[0]->ARRAY;
is_deeply [map { $names[$_->{slot}]->PV } @$map], ['$x', '$factor'], 'live lexical slots';
is_deeply [map { $_->{declared} } @$map], ['Num', undef], 'explicit and inferred locals';
is_deeply [map { $_->{inferred} } @$map], ['Int', 'Int'], 'initializer types';
$map->[0]{name} = 'changed';
is Kataron::Magic::pads(\&scale)->[0]{name}, '$x', 'metadata is a snapshot';

$ties = 0;
is scale(5), 15;
is_deeply [scale(6)], [18];
is copy_pair(2, 9), 9;
is copy_pair(9, 2), 2;
is fixed(), 42;
ok flag(1);
ok !flag(0);
is size_of('abc'), 3;
is plain(9), 9;
is twice(21), 42;
is Kataron::Magic::pads(\&plain)->[0]{name}, '$v';
is $ties, 0, 'no tie or STORE for proven locals';
is Kataron::Magic::elision(\&scale), undef, 'independent exit check retained';
eval q{ scale([]) };
like $@, qr/argument 1 expected Int/, 'input still checked';

sub expose :T(Int -> Int) ($n) {
    my $x :T(Int) = $n;
    our $alias = \$x;
    $x
}
sub increment :T(Int -> Int) ($n) { my $x :T(Int) = $n + 1; $x }
sub nested :T(Int -> Int) ($n) {
    my $x :T(Int) = $n;
    if ($n) { my $x :T(Int) = 0; nested($x) }
    $x
}
for my $cv (\&expose, \&increment, \&nested) {
    is_deeply Kataron::Magic::pads($cv), [], 'unsafe or unrecognized body stays checked';
}
is expose(7), 7;
eval { ${$main::alias} = 'wrong' };
like $@, qr/assignment expected Int/, 'escaped reference still checked';
is ${$main::alias}, 7, 'failed write preserves old value';
is increment(2), 3;
is nested(8), 8;
is $ties, 5, 'independent storage for aliases, shadowed names and recursion';

package Local::Custom;
our $calls;
use Kataron -runtime;
BEGIN {
    no warnings 'redefine';
    my $handler = \&MODIFY_SCALAR_ATTRIBUTES;
    *MODIFY_SCALAR_ATTRIBUTES = sub { ++$calls; goto &$handler };
}
sub kept :T(Int -> Int) ($n) { my $x :T(Int) = $n; $x }

package main;
is_deeply Kataron::Magic::pads(\&Local::Custom::kept), [], 'custom attribute handler opts out';
is Local::Custom::kept(5), 5;
is $Local::Custom::calls, 1, 'handler runs on the original path';
done_testing;

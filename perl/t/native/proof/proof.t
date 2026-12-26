use lib 't/lib';
use KataronTest::Native qw(--runtime-only);
use v5.40;
use Test::More;
use Scalar::Util qw(dualvar);
use Kataron;

# The proof uses executable ops and pad identities, never source spelling.
sub exact($n: Int): Int {return $n}
sub same<a: Type>($x: a): a {$x}
sub literal(): Int { 42 }
sub wrong_constant(): Int { 'bad' }
sub replaced($n: Int): Int { $n='bad'; return $n }
sub altered($r: ArrayRef<Int>): ArrayRef<Int> { push @$r,'bad'; $r }
sub other_pad($n: Int): Int { my $m='bad'; $m }
is Kataron::Magic::elision(\&exact),'parameter';
is Kataron::Magic::elision(\&same),'parameter';
is Kataron::Magic::elision(\&literal),'constant';
is literal(),42;
eval { exact('bad') };
like $@,qr/argument 1 expected Int/, 'the entry check remains';
eval { same() };
like $@,qr/Too few arguments/, 'Perl still checks arity';
for (\&wrong_constant,\&replaced,\&altered,\&other_pad) {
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

# All paths must yield one compatible value. Every argument is still
# checked, including the side not selected by the branch.
package Id {
    def __PACKAGE__: Type;
}
BEGIN { Kataron::Runtime::scalar_variant('main::Id', 'Int') }
package Other {
    def __PACKAGE__: Type;
}
BEGIN { Kataron::Runtime::scalar_variant('main::Other', 'Int') }
sub select_one<a: Type>($f: Bool, $x: a, $y: a): a { $f ? $x : $y }
sub first<a: Type>($x: a, $y: a): a { return $x if defined $x; $y }
sub fallback($x: Int, $y: Int): Int { return $x unless $y; 2 }
sub second($x: Str, $y: Int): Int { $y }
sub project<a: Type, b: Type>($x: a, $y: b, $z: b): b { $z }
sub widen($x: Int): Any { $x }
sub number($x: Num): Num { $x + 0 }
my $choose = sub ($flag: Bool, $n: Int): Int { $flag ? $n : 0 };
for (\&select_one, \&first, \&fallback, $choose) {
    is Kataron::Magic::elision($_), 'branches', 'both exits proven';
}
for (\&second, \&project, \&widen) {
    is Kataron::Magic::elision($_), 'parameter', 'verified input projection';
}
is_deeply [select_one(!!0,1,2)], [2];
is Id::unwrap(select_one(!!1,Id(3),Id(4))), 3;
is scalar first(undef,undef), undef;
is scalar first(0,7), 0;
is_deeply [first([1],[2])], [[1]];
is fallback(9,0), 9;
is fallback(9,1), 2;
is $choose->(!!0,42), 0;
is $choose->(!!1,42), 42;
is project(7,'a','b'), 'b';
eval { project('ok',7,'bad') };
like $@, qr/argument 3 expected var/;
eval { select_one(!!1, Id(1), Other(2)) };
like $@, qr/argument 3 expected var/, 'unused branch still constrains a';
eval { select_one(1, 2, 3) };
like $@, qr/argument 1 expected Bool/;
eval { second([], 1) };
like $@, qr/argument 1 expected Str/;
eval { widen('bad') };
like $@, qr/argument 1 expected Int/;

my $dual = dualvar(42,'answer');
is second('text', $dual), 'answer', 'projection preserves the display string';
is number($dual), 42, 'an integer dualvar satisfies Num';
is first($dual, 42), 'answer', 'generic category agrees with the numeric contract';

sub bad_left($f: Int): Int { $f ? 'bad' : 1 }
sub bad_right($f: Int): Int { return 1 if $f; 'bad' }
sub bad_count($f: Int): Int { return (1,2) if $f; 0 }
sub bad_pad($f: Bool, $x: Int, $y: Str): Int { $f ? $x : $y }
sub narrow($x: Num): Int { $x }
sub overloaded($x: Any, $y: Int): Int { $x ? $y : 0 }
sub computed($x: Int): Int { $x ? $x + 1 : 0 }
sub unclear($xs: ArrayRef<Int>, $x: Int): Int { $x }
for (\&bad_left, \&bad_right, \&bad_count, \&bad_pad, \&narrow,
     \&overloaded, \&computed, \&unclear) {
    is Kataron::Magic::elision($_), undef, 'retain checks on unproven paths';
}
eval { my $r = bad_left(1) };
like $@, qr/return expected Int/;
eval { my $r = bad_right(0) };
like $@, qr/return expected Int/;
eval { my @r = bad_count(1) };
like $@, qr/expected one result/;
eval { my $r = bad_pad(!!0, 1, 'bad') };
like $@, qr/return expected Int/;
eval { my $r = narrow(1.5) };
like $@, qr/return expected Int/;
done_testing;

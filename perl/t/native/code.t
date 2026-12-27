use lib 't/lib';
use KataronTest::Native qw(--runtime-only);
use v5.40;
use Test::More;
use Kataron;

def Count: Type = Int;
sub next_id($n: Count): Count { $n + 1 }
sub recursive($n: Int): Int { $n ? recursive($n - 1) + 1 : 0 }
sub two_args($i: Int, $s: Str): Str { $s x $i }
sub unchecked ($n) { $n }
sub wrong($n: Int): Int { 'wrong' }
sub pair(): Int { (1,2) }
sub context(): Str { wantarray ? 'list' : 'scalar' }
sub early($n: Int): Int { return 'wrong' if $n; 0 }
sub generic<a: Type>($n: a): a { $n }
sub optional($n: Int = 42): Int { $n }
sub factory ($offset) { return sub ($n: Int): Int { $offset + $n } }

ok Kataron::Magic::native($_), "installed on $_"
    for \&next_id, \&recursive, \&two_args, \&wrong, \&pair, \&context, \&early, \&generic;
ok !Kataron::Magic::native($_), "no native dispatch for $_"
    for \&unchecked, \&optional;
is unchecked('free'), 'free';
is next_id(41), 42;
is recursive(20), 20;
is two_args(2, 'a'), 'aa';
eval { next_id('x') };
like $@, qr/next_id argument 1 expected Int/;
eval { two_args(1, []) };
like $@, qr/argument 2 expected Str/;
eval { my $x = wrong(1) };
like $@, qr/wrong return expected Int/;
eval { wrong(1) };
is $@, '', 'void caller ignores the result';
eval { my $x = early(1) };
like $@, qr/return expected Int/, 'early return cannot skip validation';
is optional(),42;
is scalar pair(), 2;
eval { my @x = pair() };
like $@, qr/expected one result/;
is scalar context(),'scalar';
is_deeply [context()], ['list'];

my ($a,$b) = (factory(2),factory(10));
ok Kataron::Magic::native($a) && Kataron::Magic::native($b), 'clone_cv carries the plan';
is $a->(3), 5;
is $b->(3), 13;
eval { $b->('x') };
like $@, qr/argument 1 expected Int/;
is $a->(4), 6, 'exception unwound only the failed call';

package Local::Once {
    sub TIESCALAR { bless +{reads=>0}, shift }
    sub FETCH { ++$_[0]{reads} == 1 ? 42 : 'oops' }
}
tie my $v, 'Local::Once';
sub read_once(): Int { $v }
is scalar read_once(), 42, 'return the actual checked FETCH';
is tied($v)->{reads}, 1;
tie my $arg, 'Local::Once';
is next_id($arg), 43;
is tied($arg)->{reads}, 1, 'signature binding fetched once';

sub accept($x: Int): Int {$x}
sub transfer($x: Int = 0): Int { return $x }
for my $value (undef, 'bad', '7', 7, -1.5, 3.0, 'Inf', 'NaN', [], +{}) {
    my @ok = map { !!eval { my $result = $_->($value); 1 } } (\&accept, \&transfer);
    is $ok[0], $ok[1], 'native and wrapped Int agree';
}
sub boolean($x: Bool): Bool { $x }
sub floating($x: Num): Num { $x }
sub missing($x: Undef): Undef { $x }
sub anything($x: Any): Any { $x }
ok boolean(!!1);
eval { boolean(1) };
like $@, qr/expected Bool/;
is floating(1.25), 1.25;
is missing(undef), undef;
eval { missing(0) };
like $@, qr/expected Undef/;
is_deeply anything([42]), [42];
my $optional = sub ($x: Int = 0): Int { $x };
is $optional->(), 0;
eval { $optional->('bad') };
like $@, qr/expected Int/, 'optional closure uses a checked boundary';
done_testing;

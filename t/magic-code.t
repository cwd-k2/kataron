use v5.40;
use Test::More;
use Kataron -runtime;

type Count = Int;
sub next_id :T(Count -> Count) ($n) { $n + 1 }
sub recursive :T(Int -> Int) ($n) { $n ? recursive($n - 1) + 1 : 0 }
sub two_args :T(Int, Str -> Str) ($i, $s) { $s x $i }
sub unchecked ($n) { $n }
sub wrong :T(Int -> Int) ($n) { 'wrong' }
sub pair :T(-> Int) () { (1,2) }
sub context :T(-> Str) () { wantarray ? 'list' : 'scalar' }
sub early :T(Int -> Int) ($n) { return 'wrong' if $n; 0 }
sub generic :T(a -> a) ($n) { $n }
sub optional :T(Int -> Int) ($n = 42) { $n }
sub factory ($offset) { return sub :T(Int -> Int) ($n) { $offset + $n } }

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
    sub TIESCALAR { bless {reads=>0}, shift }
    sub FETCH { ++$_[0]{reads} == 1 ? 42 : 'oops' }
}
tie my $v, 'Local::Once';
sub read_once :T(-> Int) () { $v }
is scalar read_once(), 42, 'return the actual checked FETCH';
is tied($v)->{reads}, 1;
tie my $arg, 'Local::Once';
is next_id($arg), 43;
is tied($arg)->{reads}, 1, 'signature binding fetched once';

sub accept :T(Int -> Int) ($x) {$x}
sub transfer :T(Int -> Int) ($x = 0) { return $x }
for my $value (undef, 'bad', '7', 7, -1.5, 3.0, 'Inf', 'NaN', [], {}) {
    my @ok = map { !!eval { my $result = $_->($value); 1 } } (\&accept, \&transfer);
    is $ok[0], $ok[1], 'native and wrapped Int agree';
}
sub boolean :T(Bool -> Bool) ($x) { $x }
sub floating :T(Num -> Num) ($x) { $x }
sub missing :T(Undef -> Undef) ($x) { $x }
sub anything :T(Any -> Any) ($x) { $x }
ok boolean(!!1);
eval { boolean(1) };
like $@, qr/expected Bool/;
is floating(1.25), 1.25;
is missing(undef), undef;
eval { missing(0) };
like $@, qr/expected Undef/;
is_deeply anything([42]), [42];
eval q{ my $unsupported = sub :T(a -> a) ($x = 0) { $x }; };
like $@, qr/unsupported anonymous runtime contract/, 'never silently drop an anonymous contract';
done_testing;

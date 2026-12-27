use v5.40;
use Test::More;
use Scalar::Util qw(dualvar);
use Kataron::Boundary ();
use Kataron::Runtime::Scalar ();

my $var = [var => 'a'];
my $vars = +{ keep => 'Str' };
tie my $value, 'Kataron::Runtime::Scalar', [array => $var], $vars;
$value = [];
eval { $value = [42,'x'] };
like $@, qr/assignment expected array/, 'reject inconsistent write';
is_deeply $value, [], 'old value survives';
is_deeply $vars, +{ keep => 'Str' }, 'failed write does not constrain later writes';
ok eval { $value = ['x']; 1 }, 'retry can bind a different category';
is $vars->{a}, 'Str', 'successful write commits';
eval { $value = [42] };
like $@, qr/assignment expected array/, 'successful bindings remain in force';

for my $case (
    [[apply => 'f', [$var]], [42,'x']],
    [[record => +{ id => [0,['Int']] }, 'r'], +{ id=>'bad', extra=>42 }],
    [[intersection => $var, ['Int']], 'bad'],
    [[refined => $var, sub { 0 }, 'false'], 42],
) {
    my %env;
    ok !Kataron::Boundary->matches(@$case,\%env), "reject $case->[0][0]";
    is_deeply \%env, +{}, 'no speculative bindings escape';
}
my %env;
eval { Kataron::Boundary->matches([refined => $var, sub { die "predicate\n" }, 'throws'], 1,\%env) };
is $@, "predicate\n", 'predicate exception propagates';
is_deeply \%env, +{}, 'exception discards bindings';
for my $case ([dualvar(42,'answer'),1], [dualvar(2.5,'2'),0], ['-2',1], ['Inf',0], ['NaN',0]) {
    is !!Kataron::Boundary->matches(['Int'],$case->[0],+{}), !!$case->[1], "integer boundary $case->[0]";
}
for my $bad (undef, [], ['UnknownTag'], ['array'], ['Int', 1], ['union'], ['record', +{}, 'r', 1]) {
    ok !Kataron::Boundary->matches($bad, 1, +{}), 'reject malformed descriptor';
}
eval { Kataron::Contract::assert_abi('incompatible') };
like $@, qr/descriptor ABI mismatch/;
done_testing;

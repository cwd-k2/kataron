use lib 't/lib';
use KataronTest::Native qw(--runtime-only);
use v5.40;
use Test::More;
use Kataron;
use Scalar::Util qw(weaken);

# The initializer contributes a BEGIN plan at the declaration's position.
my $identity: (Int) -> Int = sub ($x: Int): Int { $x };
is $identity->(42), 42;
eval { $identity->('bad') };
like $@, qr/expected Int/;

sub capture_slot<a: Type>($x: a): Any {
    my $slot: ArrayRef<a> = [$x];
    return \$slot;
}
my ($num, $str) = (capture_slot(1), capture_slot('text'));
$$num = [3];
$$str = ['new'];
eval { $$num = ['wrong'] };
like $@, qr/assignment expected array/;
is_deeply $$num, [3], 'failed store leaves the escaped pad intact';
is_deeply $$str, ['new'], 'bindings belong to one call';
my $tie = tied $$num;
weaken $tie;
undef $num;
ok !defined $tie, 'guard released with last reference';

package NativeId {
    def __PACKAGE__: Type;
}
BEGIN { Kataron::Runtime::scalar_variant('main::NativeId', 'Int') }
my $id = NativeId(11);
is(Kataron::Runtime::Boundary->brand($id), 'main::NativeId');
is(Kataron::Boundary->brand($id), undef, 'loading XS does not change the portable backend');
is Kataron::Magic::_contract_abi(), Kataron::Contract::ABI();
done_testing;

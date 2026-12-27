use v5.40;
use Test::More;
use FindBin;
use lib "$FindBin::Bin/../../../../example/migration/lib";

BEGIN {
    $ENV{KATARON_BIN} //= "$FindBin::Bin/../../../../target/debug/kataron";
    for my $file (qw(Data/Validator.pm Function/Return.pm Types/Common/Numeric.pm Moo.pm Mouse.pm)) {
        next if eval { require $file; 1 };
        plan skip_all => "$file is optional"
            if !$ENV{KATARON_REQUIRE_FRAMEWORKS} && $@ =~ /^Can't locate \Q$file\E in/;
        die $@;
    }
    plan skip_all => 'requires checker' unless -x $ENV{KATARON_BIN} || $ENV{KATARON_REQUIRE_FRAMEWORKS};
}

use Data::Validator;
use Function::Return no_check => 0;
use Types::Common::Numeric qw(PositiveInt PositiveOrZeroInt);
use Kataron::Adapter::TypeTiny qw(kataron_type);
use Kataron::Adapter::Mouse qw(mouse_type);
use Billing::Charge ();
use Billing::Tiny ();
use Billing::Total ();

my $validator = Data::Validator->new(
    cents  => mouse_type(PositiveInt),
    units  => +{ isa => mouse_type(PositiveInt),       default => 1 },
    credit => +{ isa => mouse_type(PositiveOrZeroInt), default => 0 },
);

# 1. The existing single-result API accepts a hash reference.
sub original :Return(PositiveInt) {
    my $o = $validator->validate($_[0]);
    die "Order too large\n" if $o->{cents} > 999999 || $o->{units} > 999999 || $o->{credit} > 999999;
    return $o->{cents} * $o->{units} - $o->{credit};
}

# 2. Keep named arguments and defaults. Replace the calculation and :Return.
sub mixed ($input) {
    my $o = $validator->validate($input);
    return Billing::Charge::calculate($o->{cents}, $o->{units}, $o->{credit});
}

# Existing objects stay in use even after migrating the billing functions.
{
    package CatalogueItem;
    use Moo;
    use Types::Common::Numeric qw(PositiveInt);
    has cents => (is => 'ro', isa => PositiveInt, required => 1);
}
{
    package Basket;
    use Mouse;
    use Types::Common::Numeric qw(PositiveInt);
    use Kataron::Adapter::Mouse qw(mouse_type);
    has units => (is => 'ro', isa => mouse_type(PositiveInt), required => 1);
}

my $item = CatalogueItem->new(cents => 250);
my $basket = Basket->new(units => '003');
my $order = +{ cents => $item->cents, units => $basket->units, credit => 50 };

for my ($stage, $total) (
    '1. Data::Validator and Function::Return' => \&original,
    '2. Data::Validator and Kataron' => \&mixed,
    '3. Kataron with Type::Tiny inputs' => \&Billing::Tiny::total,
    '4. Kataron only' => \&Billing::Total::total,
) {
    subtest $stage => sub {
        is scalar $total->($order), 700, 'Moo price, Mouse quantity and credit';
        is scalar $total->(+{cents => 250}), 250, 'missing units and credit use defaults';
        is scalar $total->(+{cents => 1, credit => 0}), 1, 'explicit zero credit';
        is scalar $total->(+{cents => 999999, units => 999999}), 999998000001, 'inclusive limit';
        is scalar $total->(+{cents => '012', credit => '-0'}), 12, 'decimal input and signed zero';
        for my ($reason, $input) (
            'missing price'    => +{},
            'unknown key'      => +{cents => 250, unit => 3},
            'explicit undef'   => +{cents => 250, units => undef},
            'zero units'       => +{cents => 250, units => 0},
            'negative credit'  => +{cents => 250, credit => -1},
            'reference'        => +{cents => []},
            'exponent'         => +{cents => '1e2'},
            'trailing newline' => +{cents => "12\n"},
            'plus sign'        => +{cents => '+12'},
            'fraction'         => +{cents => '2.5'},
            'limit'            => +{cents => 1000000},
            'zero charge'      => +{cents => 250, credit => 250},
            'negative charge'  => +{cents => 250, credit => 251},
        ) {
            ok !eval { my $amount = $total->($input); 1 }, "reject $reason";
        }
    };
}
is_deeply $order, +{cents => 250, units => '003', credit => 50}, 'no input coercion';

# Prove that the old return hook really ran and that the new path checked
# the same failing operation. Both calls deliberately request a scalar.
eval { my $amount = original(+{cents => 5, credit => 6}) };
like $@, qr/Invalid return/, 'original result rejected by Function::Return';
eval { my $amount = mixed(+{cents => 5, credit => 6}) };
like $@, qr/Credit covers/, 'mixed path reaches the typed calculation';

# The other direction is opt-in. Keep both CPAN APIs, deliberately adopt
# Kataron's integer semantics, and check that neither adapter coerces.
sub echo_units :Return(kataron_type('Int')) { return $_[0] }
my $units = Data::Validator->new(units => mouse_type(kataron_type('Int')));
is scalar echo_units('1e2'), '1e2', 'Kataron return constraint in Function::Return';
is $units->validate(units => '1e2')->{units}, '1e2', 'Kataron input constraint in Data::Validator';
eval { my $value = echo_units('1.5') };
like $@, qr/Invalid return/, 'reject fractional result';
eval { $units->validate(units => '1.5') };
like $@, qr/Invalid value/, 'reject fractional input';
done_testing;

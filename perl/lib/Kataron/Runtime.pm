package Kataron::Runtime;
use v5.40;
use Kataron ();
die "Kataron: native output requires a Magic v2 build (see docs/reference/magic.md)\n"
    unless defined &Kataron::Magic::native;
use Kataron::Runtime::Boundary ();
Kataron::Contract::assert_abi(Kataron::Magic::_contract_abi());
use Kataron::Runtime::Variants qw(scalar_variant);
use Kataron::Runtime::Attributes ();
use Kataron::Runtime::Plans qw(plan);

our ($parameters, $current);

# Keep the tie and its descriptor on the actual pad variable. An lvalue
# sub needs the original alias in @_ and must not copy it into a signature.
sub guard :lvalue {
    tie $_[0], 'Kataron::Runtime::Scalar', $_[1], $_[2], 'Kataron::Runtime::Boundary';
    $_[0]
}

sub import ($class) {
    $^H{'Kataron/runtime'} = 1;
    Kataron::Runtime::Attributes::install(scalar caller);
}
1;

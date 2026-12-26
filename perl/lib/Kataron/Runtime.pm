package Kataron::Runtime;
use v5.40;
use Kataron ();
die "Kataron: native output requires a Magic v2 build (see docs/reference/magic.md)\n"
    unless defined &Kataron::Magic::native;
use Kataron::Boundary ();
use Kataron::Runtime::Variants qw(scalar_variant unpack_variant);
use Kataron::Runtime::Attributes ();
use Kataron::Runtime::Plans qw(plan guard);

our ($parameters, $current);

sub import ($class) {
    $^H{'Kataron/runtime'} = 1;
    Kataron::Runtime::Attributes::install(scalar caller);
}
1;

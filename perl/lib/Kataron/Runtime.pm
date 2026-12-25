package Kataron::Runtime;
use v5.40;
use Kataron ();
die "Kataron: native output requires a Magic v2 build (see docs/reference/magic.md)\n"
    unless defined &Kataron::Magic::native;
use Kataron::Optree ();
use Kataron::Boundary ();
*matches = \&Kataron::Boundary::matches;
*check = \&Kataron::Boundary::check;
use Kataron::Runtime::Descriptor qw(native_type scalar_variant unpack_variant);
use Kataron::Runtime::Scalar ();

our ($parameters, $current);
# The compiler supplies descriptors. No source grammar is interpreted here.
my (%plans, %hooks, %guards);
sub plan ($id, @args) { $plans{$id} = \@args }
sub guard ($id,$type) { $guards{$id} = $type }
sub attach ($ref,$id) {
    my ($name,$params,@types) = @{delete($plans{$id}) // die "Kataron: missing CV plan"};
    my @native = map { native_type($_, scalar @$params) } @types;
    Kataron::Optree::register($ref);
    die "Kataron: cannot install native contract for $name\n"
        unless Kataron::Magic::_prepare($ref,$name,$params,@native);
}

sub import ($class) {
    my $pkg = caller;
    $^H{'Kataron/runtime'} = 1;
    return if exists $hooks{$pkg};
    for my $kind (qw(CODE SCALAR)) {
        no strict 'refs';
        no warnings 'redefine';
        my $hook = join "::", $pkg, "MODIFY_" . $kind . "_ATTRIBUTES";
        my $previous = *{$hook}{CODE};
        *{$hook} = sub ($target, $ref, @attrs) {
            my @rest;
            for (@attrs) {
                if ($kind eq 'CODE' && /\AKataronPlan\((\d+_\d+)\)\z/) {
                    attach($ref,$1);
                } elsif ($kind eq 'SCALAR' && /\AKataronSlot\((Int|Num|Str|Bool|Undef)\)\z/) {
                    tie $$ref, 'Kataron::Runtime::Scalar', [$1], {};
                } elsif ($kind eq 'SCALAR' && /\AKataronGuard\((\d+_[a-f0-9]+)\)\z/) {
                    tie $$ref, 'Kataron::Runtime::Scalar', $guards{$1}, $current // {};
                } else { push @rest, $_ }
            }
            return $previous && @rest ? $previous->($target, $ref, @rest) : @rest;
        };
        $hooks{$pkg} = $previous ? 0 : *{$hook}{CODE} if $kind eq 'SCALAR';
    }
}
sub owns_scalar_hook ($pkg) {
    no strict 'refs';
    return $hooks{$pkg} && $hooks{$pkg} == *{"$pkg\::MODIFY_SCALAR_ATTRIBUTES"}{CODE};
}

1;

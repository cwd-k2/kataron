package Kataron::Runtime::Attributes;
use v5.40;
use Kataron::Contract ();
use Kataron::Runtime::Plans ();
use Kataron::Runtime::Scalar ();
use Kataron::Runtime::Registry ();

sub install ($pkg) {
    my $registry = Kataron::Runtime::Registry::instance();
    for my $kind (qw(CODE SCALAR)) {
        no strict 'refs';
        no warnings 'redefine';
        my $hook = join "::", $pkg, "MODIFY_" . $kind . "_ATTRIBUTES";
        my $previous = *{$hook}{CODE};
        next if $registry->installed($hook, $previous);
        *{$hook} = sub ($target, $ref, @attrs) {
            my @rest;
            for (@attrs) {
                if ($kind eq 'CODE' && /\AKataronPlan\((\d+_\d+)\)\z/) {
                    Kataron::Runtime::Plans::attach($ref,$1);
                } elsif ($kind eq 'SCALAR' && /\AKataronSlot\((\w+)\)\z/
                    && Kataron::Contract::slot_type($1)) {
                    tie $$ref, 'Kataron::Runtime::Scalar', [$1], +{}, 'Kataron::Runtime::Boundary';
                } else { push @rest, $_ }
            }
            return $previous && @rest ? $previous->($target, $ref, @rest) : @rest;
        };
        $registry->remember_hook($hook, *{$hook}{CODE}, !$previous);
    }
}
sub owns_scalar_hook ($pkg) {
    no strict 'refs';
    my $hook = "$pkg\::MODIFY_SCALAR_ATTRIBUTES";
    return Kataron::Runtime::Registry::instance()->owns($hook, *{$hook}{CODE});
}

1;

package Kataron::Runtime::Attributes;
use v5.40;
use Kataron::Runtime::Plans ();
use Kataron::Runtime::Scalar ();

my %hooks;
sub install ($pkg) {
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
                    Kataron::Runtime::Plans::attach($ref,$1);
                } elsif ($kind eq 'SCALAR' && /\AKataronSlot\((Int|Num|Str|Bool|Undef)\)\z/) {
                    tie $$ref, 'Kataron::Runtime::Scalar', [$1], {};
                } elsif ($kind eq 'SCALAR' && /\AKataronGuard\((\d+_[a-f0-9]+)\)\z/) {
                    tie $$ref, 'Kataron::Runtime::Scalar', Kataron::Runtime::Plans::guard_type($1),
                        $Kataron::Runtime::current // {};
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

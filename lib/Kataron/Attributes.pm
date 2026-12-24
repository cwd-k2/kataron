package Kataron::Attributes;
use v5.40;
use Kataron::Registry ();

my %scalar_hooks;

sub install ($pkg, $opts) {
    my $types = Kataron::Registry::types($pkg);
    for my $kind (qw(CODE SCALAR)) {
        no strict 'refs';
        no warnings 'redefine';
        my $hook = "${pkg}::MODIFY_${kind}_ATTRIBUTES";
        my $previous = *{$hook}{CODE};
        *{$hook} = sub ($target, $ref, @attrs) {
            die "Kataron: duplicate :T attribute\n" if (grep { /\AT\(/ } @attrs) > 1;
            my @rest;
            for my $a (@attrs) {
                if ($a =~ /\AT\((.+)\)\z/s) {
                    if ($kind eq 'CODE' && $opts->{'-check'} && ${^GLOBAL_PHASE} eq 'START') {
                        require Kataron::Optree;
                        Kataron::Optree::register($ref);
                    }
                    Kataron::Runtime::attach($types, $target, $ref, $kind, $1) if $opts->{'-runtime'};
                } else { push @rest, $a }
            }
            return $previous && @rest ? $previous->($target, $ref, @rest) : @rest;
        };
        $scalar_hooks{$pkg} = *{$hook}{CODE} if $kind eq 'SCALAR' && !$previous;
    }
}

sub owns_scalar_hook ($pkg) {
    no strict 'refs';
    my $hook = *{"${pkg}::MODIFY_SCALAR_ATTRIBUTES"}{CODE} // return;
    return $scalar_hooks{$pkg} && $scalar_hooks{$pkg} == $hook;
}

1;

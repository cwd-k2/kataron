package Kataron::Adapter;
use v5.40;
use Exporter 'import';
use Kataron::Registry ();
use Kataron::Runtime ();
our @EXPORT_OK = qw(moo_isa mouse_isa predicate);

# Frameworks that accept a boolean predicate can use this directly.
sub predicate ($expr, $pkg = scalar caller) {
    my $type = Kataron::Runtime::type(Kataron::Registry::types($pkg), $expr);
    return sub ($value) { !!Kataron::Runtime::matches($type, $value, {}) };
}

sub moo_isa ($expr) {
    my $type = Kataron::Runtime::type(Kataron::Registry::types(scalar caller), $expr);
    return sub ($value, @rest) { Kataron::Runtime::check($type, $value, {}, "Moo $expr") };
}

sub mouse_isa ($expr) {
    require Mouse;
    require Mouse::Meta::TypeConstraint;
    my $pkg = caller;
    my $valid = predicate($expr, $pkg);
    return Mouse::Meta::TypeConstraint->new(
        name => "$pkg\::$expr",
        constraint => sub { $valid->($_[0]) },
    );
}
1;

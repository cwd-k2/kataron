package Kataron::Adapter::TypeTiny;
use v5.40;
use Exporter 'import';
use Kataron::Boundary ();
use Type::Tiny ();
our @EXPORT_OK = qw(kataron_type mouse_type);

# Only value primitives are self-contained. No parsing, project lookup,
# user-supplied descriptors or evaluation of type expressions here.
sub kataron_type ($name) {
    die "Expected a Kataron value primitive\n"
        unless defined($name) && !ref($name) && Kataron::Contract::atom($name) && $name ne 'Void';
    my $type = [$name];
    return Type::Tiny->new(
        name => "Kataron$name",
        constraint => sub { Kataron::Boundary->matches($type, $_, {}) },
    );
}

# Keep Mouse optional even when Moo and Type::Params use this adapter.
sub mouse_type ($type) {
    die "Expected a Type::Tiny constraint\n" unless $type isa Type::Tiny;
    require Mouse::Meta::TypeConstraint;
    return Mouse::Meta::TypeConstraint->new(
        name => $type->display_name,
        constraint => sub { $type->check($_[0]) },
    );
}
1;

package Kataron::Adapter::TypeTiny;
use v5.40;
use Exporter 'import';
use Kataron::Boundary ();
use Type::Tiny ();
our @EXPORT_OK = qw(kataron_type mouse_type tiny_check);

# Only value primitives are self-contained. No parsing, project lookup,
# user-supplied descriptors or evaluation of type expressions here.
sub kataron_type ($name) {
    die "Expected a Kataron value primitive\n"
        unless defined($name) && !ref($name) && Kataron::Contract::atom($name) && $name ne 'Void';
    my $type = [$name];
    return Type::Tiny->new(
        name => "Kataron$name",
        constraint => sub { Kataron::Boundary->matches($type, $_, +{}) },
    );
}

# Preserve the source constraint, including parameterized and project types.
# A successful check neither coerces the value nor proves a static mapping.
sub tiny_check ($type, $value) {
    die "Expected a Type::Tiny constraint\n" unless $type isa Type::Tiny;
    return $type->check($value) ? true : false;
}

# Preserve existing imports without loading the optional Mouse bridge
# when only kataron_type or tiny_check is used.
sub mouse_type ($type) {
    require Kataron::Adapter::Mouse;
    return Kataron::Adapter::Mouse::mouse_type($type);
}
1;

=head1 NAME

Kataron::Adapter::TypeTiny - exchange predicates with Type::Tiny

=head1 SYNOPSIS

    use Kataron::Adapter::TypeTiny qw(kataron_type tiny_check);
    my $integer = kataron_type('Int');
    my $valid = tiny_check($integer, $value);

=head1 DESCRIPTION

C<kataron_type> makes a Type::Tiny constraint for a Kataron value primitive.
Moo accepts this object directly. C<tiny_check> runs an existing Type::Tiny
predicate without coercing the value. Neither establishes a static mapping.

For C<mouse_type>, use L<Kataron::Adapter::Mouse>. The old import still works.

=cut

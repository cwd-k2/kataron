package Kataron::Adapter::Mouse;
use v5.40;
use Exporter 'import';
use Type::Tiny ();
our @EXPORT_OK = qw(mouse_type);

# Type::Tiny's native ->mouse_type can also install coercions. Only
# delegate the predicate here, so a validator never changes the input.
sub mouse_type ($type) {
    die "Expected a Type::Tiny constraint\n" unless $type isa Type::Tiny;
    require Mouse::Meta::TypeConstraint;
    return Mouse::Meta::TypeConstraint->new(
        name => $type->display_name,
        constraint => sub { $type->check($_[0]) },
    );
}
1;

=head1 NAME

Kataron::Adapter::Mouse - supply a check-only Mouse constraint

=head1 SYNOPSIS

    use Kataron::Adapter::Mouse qw(mouse_type);
    use Types::Standard qw(Int);
    my $constraint = mouse_type(Int);

=head1 DESCRIPTION

Accepts a Type::Tiny object and delegates validation to its C<check> method.
Use the result with Mouse or Data::Validator. Coercions are not copied.

=cut

package Service;
use v5.40;
use Mouse;
use Mouse::Meta::TypeConstraint;
use NetworkTypes qw(Port);

my %constraints;
BEGIN {
    $constraints{Port} = Mouse::Meta::TypeConstraint->new(
        name => 'NetworkTypes::Port',
        constraint => sub { !!eval { NetworkTypes::check_port($_[0]); 1 } },
    );
}
sub mouse_isa ($name) { $constraints{$name} }

has port => (is => 'ro', isa => mouse_isa('Port'), required => 1);
1;

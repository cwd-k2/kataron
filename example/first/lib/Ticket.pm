package Ticket;
use strict;
use warnings;

sub label {
    my ($project, $id) = @_;
    return "$project-$id";
}

1;

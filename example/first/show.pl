use strict;
use warnings;
use Ticket ();
my $label = Ticket::label("job", 42);
print "$label\n";

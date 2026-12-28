package Demo::Lookup;
use v5.40;

sub count_fields($row) { scalar keys %$row }
sub get($row, $key) { $row->{$key} }
1;

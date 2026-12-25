use strict;
use warnings;
use JSON::PP qw(decode_json);

my $data = decode_json('{"items":[2,3]}');
my $total = 0;
$total += $_ for @{$data->{items}};
print "$total\n";

use strict;
use warnings;

my $port = shift @ARGV // '8080';
die "bad port\n" unless $port =~ /^\d+$/ && $port <= 65535;
print $port + 1, "\n";

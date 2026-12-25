use strict;
use warnings;

my $path = shift // die "missing path\n";
open my $fh, '<', $path or die "$path: $!";
my $count = 0;
while (my $line = <$fh>) {
    chomp $line;
    ++$count if length $line;
}
close $fh or die $!;
print "$count\n";

use strict;
use warnings;

my $sum = 0;
while (<STDIN>) {
    chomp;
    my ($name, $value) = split /\t/;
    next unless defined $value && $value =~ /^\d+$/;
    $sum += $value;
}
print "$sum\n";

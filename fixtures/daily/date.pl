use strict;
use warnings;

my $date = $ARGV[0] // '2026-12-25';
if ($date =~ /^(\d+)-(\d+)-(\d+)$/) {
    my ($year, $month, $day) = ($1, $2, $3);
    print $year + 1, "-$month-$day\n";
}

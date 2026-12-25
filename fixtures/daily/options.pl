use strict;
use warnings;
use Getopt::Long qw(GetOptions);

my $limit = 10;
GetOptions('limit=i' => \$limit) or die "bad argument\n";
print $limit + 1, "\n";

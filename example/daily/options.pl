use Kataron;
use Getopt::Long qw(GetOptions);

my $limit: Int = 10;
GetOptions('limit=i' => \$limit) or die "bad argument\n";
say $limit + 1;

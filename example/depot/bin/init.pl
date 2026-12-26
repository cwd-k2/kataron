use v5.40;
use Kataron;
use Depot::Store;

my $dir = shift // die "usage: init.pl DIR\n";
die "unexpected argument\n" if @ARGV;
say Depot::Store::initialize($dir);

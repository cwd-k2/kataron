use v5.40;
use Kataron;
use Depot::Store;
use Depot::Report;

my $dir = shift // die "usage: report.pl DIR REPORT [ID]\n";
my $name = shift // die "missing report name\n";
my $key = shift // '';
die "unexpected argument\n" if @ARGV;
my $journal = Depot::Store::load($dir);
print Depot::Report::show($journal, $name, $key);

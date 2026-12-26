use v5.40;
use Kataron;
use Depot::Store;
use Depot::Input::Field;
use Depot::Input::Batch;

my $dir = shift // die "usage: post.pl DIR [commands|scanner|receipts] [revision]\n";
my $format = shift // 'commands';
my $raw = shift // '';
die "unexpected argument\n" if @ARGV;
my $expect = length($raw) ? Depot::Input::Field::number($raw, 0, 10000) : -1;
my $lines = Depot::Input::Batch::read_lines($format);
print Depot::Store::commit($dir, $lines, $expect);

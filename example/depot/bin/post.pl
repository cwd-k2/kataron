use v5.40;
use Kataron;
use Depot::Store;
use Depot::Input::Batch;

my $dir = shift // die "usage: post.pl DIR [commands|scanner|receipts|payments] [revision]\n";
my $format = shift // 'commands';
my $raw = shift // '';
die "unexpected argument\n" if @ARGV;
my $batch = Depot::Input::Batch::read_batch($format, $raw);
print Depot::Store::commit($dir, $batch);

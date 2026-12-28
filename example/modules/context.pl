package Example::Stockroom;
use v5.40;
use Demo::Stockroom ();

my $units = Demo::Stockroom::latest();
my ($sku, $count) = Demo::Stockroom::latest();
my $total = Demo::Stockroom::total($sku, $units, $count);
say "$sku $total";

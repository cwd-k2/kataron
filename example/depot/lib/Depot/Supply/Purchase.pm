package Depot::Supply::Purchase;
use v5.40;
use Kataron;
use Depot::Model qw(State Purchase);
use Depot::Index;
use Depot::Stock::Catalog;
use Depot::Supply::Vendor;

sub place($s: State, $id: Str, $vendor: Str, $sku: Str, $qty: Int, $cost: Int): Str {
    Depot::Supply::Vendor::active($s, $vendor);
    my $item = Depot::Stock::Catalog::active($s, $sku);
    my $purchase: Purchase = +{
        supplier => $vendor, sku => $sku, ordered => $qty,
        received => 0, paid => 0, cost => $cost, status => 'open'
    };
    Depot::Index::insert($s->{purchases}, $id, $purchase);
    $item->{inbound} += $qty;
    return "$id expected=$qty";
}

sub pending($s: State, $id: Str): Purchase {
    my $po = Depot::Index::fetch($s->{purchases}, $id);
    die "purchase closed\n" unless $po->{status} eq 'open';
    return $po;
}

sub outstanding[Pure]($po: Purchase): Int {
    return 0 unless $po->{status} eq 'open';
    return $po->{ordered} - $po->{received};
}

1;

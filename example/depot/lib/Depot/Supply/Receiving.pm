package Depot::Supply::Receiving;
use v5.40;
use Kataron;
use Depot::Model qw(State Purchase);
use Depot::Index;
use Depot::Stock::Movement;
use Depot::Supply::Purchase;

sub accept($s: State, $id: Str, $qty: Int): Str {
    my $po = Depot::Supply::Purchase::pending($s, $id);
    die "over delivery\n" if $qty > Depot::Supply::Purchase::outstanding($po);
    my $item = Depot::Index::fetch($s->{items}, $po->{sku});
    my $supplier = Depot::Index::fetch($s->{suppliers}, $po->{supplier});
    Depot::Stock::Movement::receive($item, $qty);
    $item->{inbound} -= $qty;
    $po->{received} += $qty;
    $supplier->{payable} += $qty * $po->{cost};
    $po->{status} = 'received' if $po->{received} == $po->{ordered};
    return "$id received=$qty";
}

# Cancel only the unreceived portion. The supplier is still owed for deliveries.
sub close_short($s: State, $id: Str): Str {
    my $po = Depot::Supply::Purchase::pending($s, $id);
    my $item = Depot::Index::fetch($s->{items}, $po->{sku});
    my $qty = Depot::Supply::Purchase::outstanding($po);
    $item->{inbound} -= $qty;
    $po->{status} = 'closed';
    return "$id cancelled=$qty";
}

1;

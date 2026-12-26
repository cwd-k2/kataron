package Depot::Stock::Policy;
use v5.40;
use Kataron;
use Depot::Model qw(State);
use Depot::Index;

sub reprice($s: State, $sku: Str, $price: Int, $cost: Int): Str {
    my $item = Depot::Index::fetch($s->{items}, $sku);
    die "sell price below cost\n" if $price < $cost;
    $item->{price} = $price;
    $item->{cost} = $cost;
    return "$sku price=$price";
}

sub threshold($s: State, $sku: Str, $qty: Int): Str {
    my $item = Depot::Index::fetch($s->{items}, $sku);
    $item->{reorder} = $qty;
    return "$sku reorder=$qty";
}

sub suspend($s: State, $sku: Str, $flag: Int): Str {
    my $item = Depot::Index::fetch($s->{items}, $sku);
    $item->{active} = 1 - $flag;
    return "$sku suspended=$flag";
}

1;

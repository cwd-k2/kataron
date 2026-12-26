package Depot::Stock::Catalog;
use v5.40;
use Kataron;
use Depot::Model qw(State Item);
use Depot::Index;

sub register($s: State, $sku: Str, $price: Int, $cost: Int, $grams: Int, $reorder: Int): Str {
    die "sell price below cost\n" if $price < $cost;
    my $item: Item = +{
        price => $price, cost => $cost, grams => $grams, reorder => $reorder,
        active => 1, units => 0, held => 0, inbound => 0, damaged => 0
    };
    return Depot::Index::insert($s->{items}, $sku, $item);
}

sub available[Pure]($item: Item): Int {
    return $item->{units} - $item->{held};
}

sub active($s: State, $sku: Str): Item {
    my $item = Depot::Index::fetch($s->{items}, $sku);
    die "item suspended: $sku\n" unless $item->{active};
    return $item;
}

1;

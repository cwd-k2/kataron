package Depot::Stock::Planning;
use v5.40;
use Kataron;
use Depot::Model qw(Item);
use Depot::Stock::Catalog;

sub shortage[Pure]($item: Item): Int {
    my $net = Depot::Stock::Catalog::available($item) + $item->{inbound};
    return 0 if !$item->{active} || $net >= $item->{reorder};
    return $item->{reorder} - $net;
}

sub carrying_cost[Pure]($item: Item): Int {
    return $item->{units} * $item->{cost};
}

sub budget[Pure]($item: Item): Int {
    return shortage($item) * $item->{cost};
}

1;

package Depot::Stock::Movement;
use v5.40;
use Kataron;
use Depot::Model qw(Item State);
use Depot::Index;
use Depot::Stock::Catalog;

sub receive($item: Item, $qty: Int): Int {
    die "bin capacity exceeded\n" if $qty + $item->{units} > 1_000_000;
    $item->{units} += $qty;
    return $item->{units};
}

sub remove($item: Item, $qty: Int): Int {
    my $free = Depot::Stock::Catalog::available($item);
    die "insufficient free stock\n" if $qty > $free;
    $item->{units} -= $qty;
    return $item->{units};
}

sub adjust($s: State, $sku: Str, $actual: Int): Str {
    my $item = Depot::Index::fetch($s->{items}, $sku);
    die "physical count below reservations\n" if $actual < $item->{held};
    my $delta = $actual - $item->{units};
    $item->{units} = $actual;
    return "$sku adjustment=$delta";
}

1;

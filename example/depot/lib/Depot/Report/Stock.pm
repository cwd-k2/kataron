package Depot::Report::Stock;
use v5.40;
use Kataron;
use Depot::Model qw(Item State);
use Depot::Report::Table;
use Depot::Stock::Catalog;
use Depot::Stock::Planning;

sub row[Pure]($id: Str, $item: Item): Str {
    my $free = Depot::Stock::Catalog::available($item);
    my $value = Depot::Stock::Planning::carrying_cost($item);
    return "$id\t$item->{units}\t$item->{held}\t$free\t$item->{inbound}\t$item->{damaged}\t$value";
}

sub inventory($s: State): Str {
    my $header = "sku\ton_hand\theld\tavailable\tinbound\tdamaged\tvalue";
    return Depot::Report::Table::render($header, $s->{items}, \&row);
}

sub restock[Pure]($id: Str, $item: Item): Str {
    my $need = Depot::Stock::Planning::shortage($item);
    return '' unless $need;
    my $budget = Depot::Stock::Planning::budget($item);
    return "$id\t$need\t$budget";
}

sub plan($s: State): Str {
    return Depot::Report::Table::render("sku\tneed\tbudget", $s->{items}, \&restock);
}

1;

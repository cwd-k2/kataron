package Depot::Report::Returns;
use v5.40;
use Kataron;
use Depot::Model qw(Credit State Item);
use Depot::Report::Table;

sub row[Pure]($id: Str, $note: Credit): Str {
    return "$id\t$note->{order}\t$note->{sku}\t$note->{qty}\t$note->{condition}\t$note->{amount}";
}

sub credits($s: State): Str {
    my $header = "credit\torder\tsku\tunits\tcondition\tamount";
    return Depot::Report::Table::render($header, $s->{credits}, \&row);
}

sub damaged[Pure]($id: Str, $item: Item): Str {
    return '' unless $item->{damaged};
    my $exposure = $item->{damaged} * $item->{cost};
    return "$id\t$item->{damaged}\t$exposure";
}

sub inspection($s: State): Str {
    return Depot::Report::Table::render("sku\tunits\tcost_at_risk", $s->{items}, \&damaged);
}

1;

package Depot::Report::Invoice;
use v5.40;
use Kataron;
use Depot::Model qw(Line State);
use Depot::Finance::Receivable;
use Depot::Index;
use Depot::Report::Table;
use Depot::Sales::Pricing;

sub row[Pure]($id: Str, $line: Line): Str {
    my $total = Depot::Sales::Pricing::extended($line);
    return "$id\t$line->{qty}\t$line->{price}\t$total\t$line->{returned}";
}

sub render($s: State, $id: Str): Str {
    my $order = Depot::Index::fetch($s->{orders}, $id);
    my $due = Depot::Finance::Receivable::balance($order);
    my $out = "$id $order->{customer} $order->{status}\n";
    my $header = "sku\tunits\tprice\tsubtotal\treturned";
    $out .= Depot::Report::Table::render($header, $order->{lines}, \&row);
    $out .= "freight=$order->{shipping} billed=$order->{billed} credit=$order->{credited}\n";
    $out .= "paid=$order->{paid} refunded=$order->{refunded} balance=$due\n";
    return $out;
}

1;

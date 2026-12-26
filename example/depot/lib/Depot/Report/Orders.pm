package Depot::Report::Orders;
use v5.40;
use Kataron;
use Depot::Model qw(Order State);
use Depot::Finance::Receivable;
use Depot::Index;
use Depot::Report::Table;
use Depot::Sales::Freight;

sub row[Pure]($id: Str, $order: Order): Str {
    my $balance = Depot::Finance::Receivable::balance($order);
    return "$id\t$order->{customer}\t$order->{status}\t$order->{billed}\t$order->{credited}\t$balance";
}

sub list_orders($s: State): Str {
    my $header = "order\tcustomer\tstatus\tbilled\tcredited\toutstanding";
    return Depot::Report::Table::render($header, $s->{orders}, \&row);
}

sub ready[Pure]($id: Str, $order: Order): Str {
    return '' unless $order->{status} eq 'confirmed' || $order->{status} eq 'packed';
    my $grams = Depot::Index::sum($order->{lines}, \&Depot::Sales::Freight::weight);
    return "$id\t$order->{status}\t$order->{zone}\t$grams";
}

sub queue($s: State): Str {
    return Depot::Report::Table::render("order\tstatus\tzone\tgrams", $s->{orders}, \&ready);
}

1;

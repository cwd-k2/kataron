package Depot::Report::Supply;
use v5.40;
use Kataron;
use Depot::Model qw(Purchase State Supplier);
use Depot::Finance::Payable;
use Depot::Report::Table;
use Depot::Supply::Purchase;

sub row[Pure]($id: Str, $po: Purchase): Str {
    my $due = Depot::Finance::Payable::due($po);
    my $open = Depot::Supply::Purchase::outstanding($po);
    return "$id\t$po->{supplier}\t$po->{sku}\t$po->{status}\t$po->{received}\t$open\t$due";
}

sub purchases($s: State): Str {
    my $header = "purchase\tvendor\tsku\tstatus\treceived\topen\tpayable";
    return Depot::Report::Table::render($header, $s->{purchases}, \&row);
}

sub vendor[Pure]($id: Str, $supplier: Supplier): Str {
    return "$id\t$supplier->{days}\t$supplier->{active}\t$supplier->{payable}";
}

sub vendors($s: State): Str {
    my $header = "vendor\tlead_days\tactive\tpayable";
    return Depot::Report::Table::render($header, $s->{suppliers}, \&vendor);
}

1;

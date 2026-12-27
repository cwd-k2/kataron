package Depot::Report::Accounts;
use v5.40;
use Kataron;
use Depot::Model qw(Customer State Order);
use Depot::Finance::Receivable;
use Depot::Report::Table;

sub row[Pure]($id: Str, $account: Customer): Str {
    my $available = $account->{limit} - $account->{balance};
    return "$id\t$account->{zone}\t$account->{balance}\t$available\t$account->{blocked}";
}

sub customers($s: State): Str {
    my $header = "account\tzone\tbalance\tavailable_credit\tblocked";
    return Depot::Report::Table::render($header, $s->{customers}, \&row);
}

sub overdue[Pure]($id: Str, $order: Order): Str {
    my $due = Depot::Finance::Receivable::balance($order);
    return '' if $due == 0;
    my $action = $due > 0 ? 'collect' : 'refund';
    return "$id\t$order->{customer}\t$action\t$due";
}

sub outstanding($s: State): Str {
    return Depot::Report::Table::render("order\taccount\taction\tbalance", $s->{orders}, \&overdue);
}

sub collectible[Pure]($id: Str, $order: Order): Str {
    my $due = Depot::Finance::Receivable::balance($order);
    return $due > 0 ? "$id\t$due" : '';
}

sub receivables($s: State): Str {
    return Depot::Report::Table::render('', $s->{orders}, \&collectible);
}

1;

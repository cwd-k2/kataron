package Depot::Audit::Accounts;
use v5.40;
use Kataron;
use Depot::Model qw(State);
use Depot::Finance::Payable;
use Depot::Finance::Receivable;
use Depot::Index;

sub receivables($s: State): Int {
    my $totals: HashRef<Int> = +{};
    for my $order (values %{$s->{orders}}) {
        my $key = $order->{customer};
        my $due = Depot::Finance::Receivable::balance($order);
        $totals->{$key} = ($totals->{$key} // 0) + $due;
    }
    my $checked = 0;
    for my $id (keys %{$s->{customers}}) {
        my $customer = Depot::Index::fetch($s->{customers}, $id);
        die "receivable mismatch: $id\n" if $customer->{balance} != ($totals->{$id} // 0);
        ++$checked;
    }
    return $checked;
}

sub payables($s: State): Int {
    my $totals: HashRef<Int> = +{};
    for my $po (values %{$s->{purchases}}) {
        my $key = $po->{supplier};
        my $due = Depot::Finance::Payable::due($po);
        die "overpaid purchase\n" if $due < 0;
        $totals->{$key} = ($totals->{$key} // 0) + $due;
    }
    my $checked = 0;
    for my $id (keys %{$s->{suppliers}}) {
        my $vendor = Depot::Index::fetch($s->{suppliers}, $id);
        die "payable mismatch: $id\n" if $vendor->{payable} != ($totals->{$id} // 0);
        ++$checked;
    }
    return $checked;
}

1;

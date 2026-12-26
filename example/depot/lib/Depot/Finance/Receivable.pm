package Depot::Finance::Receivable;
use v5.40;
use Kataron;
use Depot::Model qw(Order State);
use Depot::Index;

# A negative balance is a liability to the customer, not another payment.
sub balance[Pure]($order: Order): Int {
    my $net = $order->{billed} - $order->{credited};
    return $net - $order->{paid} + $order->{refunded};
}

sub collect($s: State, $id: Str, $amount: Int): Str {
    my $order = Depot::Index::fetch($s->{orders}, $id);
    die "payment exceeds invoice\n" if $amount > balance($order);
    my $account = Depot::Index::fetch($s->{customers}, $order->{customer});
    $account->{balance} -= $amount;
    $order->{paid} += $amount;
    return "$id paid=$amount";
}

sub refund($s: State, $id: Str, $amount: Int): Str {
    my $order = Depot::Index::fetch($s->{orders}, $id);
    die "refund exceeds credit\n" if $amount > -balance($order);
    my $account = Depot::Index::fetch($s->{customers}, $order->{customer});
    $account->{balance} += $amount;
    $order->{refunded} += $amount;
    return "$id refunded=$amount";
}

1;

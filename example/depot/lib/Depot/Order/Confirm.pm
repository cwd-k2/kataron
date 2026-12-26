package Depot::Order::Confirm;
use v5.40;
use Kataron;
use Depot::Model qw(State Order);
use Depot::Order::Draft;
use Depot::Sales::Account;
use Depot::Sales::Freight;
use Depot::Sales::Pricing;
use Depot::Stock::Catalog;

sub commit($s: State, $id: Str): Str {
    my $order = Depot::Order::Draft::require_status($s, $id, 'draft');
    my $account = Depot::Sales::Account::active($s, $order->{customer});
    my $net = Depot::Sales::Pricing::subtotal($order);
    die "empty order\n" unless $net;
    for my $line (values %{$order->{lines}}) {
        Depot::Stock::Catalog::active($s, $line->{sku});
    }
    my $shipping = Depot::Sales::Freight::quote($order, $net);
    my $total = $net + $shipping;
    die "credit limit exceeded\n" if $account->{balance} + $total > $account->{limit};
    $account->{balance} += $total;
    $order->{status} = 'confirmed';
    $order->{shipping} = $shipping;
    $order->{billed} = $total;
    return "$id billed=$total shipping=$shipping";
}

1;

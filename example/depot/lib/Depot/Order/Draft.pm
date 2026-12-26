package Depot::Order::Draft;
use v5.40;
use Kataron;
use Depot::Model qw(State Order);
use Depot::Index;
use Depot::Sales::Account;
use Depot::Sales::Freight;

sub start($s: State, $id: Str, $account: Str): Str {
    my $customer = Depot::Sales::Account::active($s, $account);
    my $order: Order = +{
        customer => $account, status => 'draft', lines => +{},
        zone => $customer->{zone}, shipping => 0, billed => 0,
        credited => 0, paid => 0, refunded => 0
    };
    return Depot::Index::insert($s->{orders}, $id, $order);
}

sub require_status($s: State, $id: Str, $status: Str): Order {
    my $order = Depot::Index::fetch($s->{orders}, $id);
    die "$id must be $status\n" unless $order->{status} eq $status;
    return $order;
}

sub redirect($s: State, $id: Str, $zone: Str): Str {
    my $order = require_status($s, $id, 'draft');
    Depot::Sales::Freight::base($zone);
    $order->{zone} = $zone;
    return "$id zone=$zone";
}

1;

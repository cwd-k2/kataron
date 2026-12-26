package Depot::Dispatch::Packing;
use v5.40;
use Kataron;
use Depot::Model qw(State Order);
use Depot::Index;
use Depot::Order::Draft;
use Depot::Sales::Account;
use Depot::Sales::Freight;

sub pack($s: State, $id: Str): Str {
    my $order = Depot::Order::Draft::require_status($s, $id, 'confirmed');
    Depot::Sales::Account::active($s, $order->{customer});
    my $grams = Depot::Index::sum($order->{lines}, \&Depot::Sales::Freight::weight);
    $order->{status} = 'packed';
    return "$id packed=$grams";
}

sub reopen($s: State, $id: Str): Str {
    my $order = Depot::Order::Draft::require_status($s, $id, 'packed');
    $order->{status} = 'confirmed';
    return "$id unpacked";
}

1;

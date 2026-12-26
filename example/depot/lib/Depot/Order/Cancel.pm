package Depot::Order::Cancel;
use v5.40;
use Kataron;
use Depot::Model qw(State);
use Depot::Index;
use Depot::Stock::Reservation;

sub cancel($s: State, $id: Str): Str {
    my $order = Depot::Index::fetch($s->{orders}, $id);
    my $stage = $order->{status};
    die "cannot cancel $stage\n" unless $stage eq 'draft' || $stage eq 'confirmed';
    my $account = Depot::Index::fetch($s->{customers}, $order->{customer});
    my $released = Depot::Stock::Reservation::finish($s, $order, 0);
    $account->{balance} -= $order->{billed};
    $order->{credited} = $order->{billed};
    $order->{status} = 'cancelled';
    return "$id released=$released";
}

1;

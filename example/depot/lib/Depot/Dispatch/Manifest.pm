package Depot::Dispatch::Manifest;
use v5.40;
use Kataron;
use Depot::Model qw(State Order Parcel);
use Depot::Index;
use Depot::Order::Draft;
use Depot::Sales::Account;
use Depot::Stock::Reservation;

sub ship($s: State, $id: Str, $carrier: Str, $tracking: Str): Str {
    my $order = Depot::Order::Draft::require_status($s, $id, 'packed');
    Depot::Sales::Account::active($s, $order->{customer});
    my $parcel: Parcel = +{
        order => $id, carrier => $carrier, tracking => $tracking,
        status => 'transit', attempts => 0
    };
    Depot::Index::insert($s->{parcels}, $tracking, $parcel);
    my $units = Depot::Stock::Reservation::finish($s, $order, 1);
    $order->{status} = 'shipped';
    return "$tracking shipped=$units";
}

sub find($s: State, $carrier: Str, $tracking: Str): Parcel {
    my $parcel = Depot::Index::fetch($s->{parcels}, $tracking);
    die "carrier mismatch\n" unless $parcel->{carrier} eq $carrier;
    return $parcel;
}

1;

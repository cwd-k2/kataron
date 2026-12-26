package Depot::Dispatch::Tracking;
use v5.40;
use Kataron;
use Depot::Model qw(State Order);
use Depot::Dispatch::Manifest;
use Depot::Order::Draft;

# Tracking notifications can arrive late or from the wrong carrier.
# Reject invalid transitions instead of rewinding a completed delivery.
sub scan($s: State, $carrier: Str, $tracking: Str, $event: Str): Str {
    my $parcel = Depot::Dispatch::Manifest::find($s, $carrier, $tracking);
    my $state = $parcel->{status};
    my $order = Depot::Order::Draft::require_status($s, $parcel->{order}, 'shipped');
    if ($event eq 'out') {
        die "not available for delivery\n" unless $state eq 'transit' || $state eq 'retry';
        die "delivery attempts exhausted\n" if $parcel->{attempts} >= 3;
        $parcel->{attempts} += 1;
    } elsif ($event eq 'retry') {
        die "no delivery attempt\n" unless $state eq 'out';
    } elsif ($event eq 'delivered') {
        die "not out for delivery\n" unless $state eq 'out';
        $order->{status} = 'delivered';
    } else {
        die "invalid scan\n";
    }
    $parcel->{status} = $event;
    return "$tracking $event";
}

1;

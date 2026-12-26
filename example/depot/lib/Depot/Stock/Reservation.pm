package Depot::Stock::Reservation;
use v5.40;
use Kataron;
use Depot::Model qw(Item State Order);
use Depot::Index;
use Depot::Stock::Movement;

sub change($item: Item, $delta: Int): Int {
    my $next = $item->{held} + $delta;
    die "reservation underflow\n" if $next < 0;
    die "insufficient free stock\n" if $next > $item->{units};
    $item->{held} = $next;
    return $next;
}

# A shipment moves held goods out of the warehouse. A cancellation
# releases them to other orders without changing the physical count.
sub finish($s: State, $order: Order, $ship: Int): Int {
    my $units = 0;
    for my $line (values %{$order->{lines}}) {
        my $item = Depot::Index::fetch($s->{items}, $line->{sku});
        my $qty = $line->{qty};
        change($item, -$qty);
        Depot::Stock::Movement::remove($item, $qty) if $ship;
        $units += $qty;
    }
    return $units;
}

1;

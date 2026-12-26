package Depot::Dispatch::Refusal;
use v5.40;
use Kataron;
use Depot::Model qw(State Order);
use Depot::Dispatch::Manifest;
use Depot::Index;
use Depot::Order::Draft;
use Depot::Stock::Movement;

# An undeliverable parcel comes back unopened. Reverse freight as well
# as goods, unlike customer returns after a successful delivery.
sub receive($s: State, $carrier: Str, $tracking: Str): Str {
    my $parcel = Depot::Dispatch::Manifest::find($s, $carrier, $tracking);
    die "no failed delivery\n" unless $parcel->{status} eq 'retry';
    my $order = Depot::Order::Draft::require_status($s, $parcel->{order}, 'shipped');
    my $customer = Depot::Index::fetch($s->{customers}, $order->{customer});
    for my $line (values %{$order->{lines}}) {
        my $item = Depot::Index::fetch($s->{items}, $line->{sku});
        Depot::Stock::Movement::receive($item, $line->{qty});
        $line->{returned} = $line->{qty};
    }
    $order->{status} = 'refused';
    $order->{credited} = $order->{billed};
    $customer->{balance} -= $order->{billed};
    $parcel->{status} = 'refused';
    return "$tracking refused";
}

1;

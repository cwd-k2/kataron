package Depot::Order::Cart;
use v5.40;
use Kataron;
use Depot::Model qw(State Order Line);
use Depot::Index;
use Depot::Order::Draft;
use Depot::Sales::Account;
use Depot::Sales::Pricing;
use Depot::Stock::Catalog;
use Depot::Stock::Reservation;

sub add($s: State, $id: Str, $sku: Str, $qty: Int): Str {
    my $order = Depot::Order::Draft::require_status($s, $id, 'draft');
    my $customer = Depot::Sales::Account::active($s, $order->{customer});
    my $item = Depot::Stock::Catalog::active($s, $sku);
    my $price = Depot::Sales::Pricing::unit($item->{price}, $customer->{discount});
    my $line: Line = +{
        sku => $sku, qty => $qty, returned => 0, price => $price,
        cost => $item->{cost}, grams => $item->{grams}
    };
    Depot::Index::insert($order->{lines}, $sku, $line);
    Depot::Stock::Reservation::change($item, $qty);
    return "$id $sku qty=$qty unit=$price";
}

sub resize($s: State, $id: Str, $sku: Str, $qty: Int): Str {
    my $order = Depot::Order::Draft::require_status($s, $id, 'draft');
    my $line = Depot::Index::fetch($order->{lines}, $sku);
    my $item = Depot::Index::fetch($s->{items}, $sku);
    my $delta = $qty - $line->{qty};
    die "item suspended\n" if $delta > 0 && !$item->{active};
    Depot::Stock::Reservation::change($item, $delta);
    if ($qty == 0) {
        delete $order->{lines}{$sku};
    } else {
        $line->{qty} = $qty;
    }
    return "$id $sku revised=$qty";
}

1;

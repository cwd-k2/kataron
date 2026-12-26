package Depot::Sales::Return;
use v5.40;
use Kataron;
use Depot::Model qw(State Order Credit);
use Depot::Index;
use Depot::Order::Draft;
use Depot::Stock::Movement;

sub receive($s: State, $credit: Str, $id: Str, $sku: Str, $qty: Int, $condition: Str): Str {
    my $order = Depot::Order::Draft::require_status($s, $id, 'delivered');
    my $line = Depot::Index::fetch($order->{lines}, $sku);
    die "return exceeds sale\n" if $line->{returned} + $qty > $line->{qty};
    my $amount = $qty * $line->{price};
    my $note: Credit = +{
        order => $id, sku => $sku, qty => $qty, amount => $amount, condition => $condition
    };
    Depot::Index::insert($s->{credits}, $credit, $note);
    my $item = Depot::Index::fetch($s->{items}, $sku);
    if ($condition eq 'sealed') {
        Depot::Stock::Movement::receive($item, $qty);
    } elsif ($condition eq 'damaged') {
        $item->{damaged} += $qty;
    } else {
        die "invalid return condition\n";
    }
    my $customer = Depot::Index::fetch($s->{customers}, $order->{customer});
    $line->{returned} += $qty;
    $order->{credited} += $amount;
    $customer->{balance} -= $amount;
    return "$credit credit=$amount";
}

1;

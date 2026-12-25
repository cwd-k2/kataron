package Pricing;
use Kataron;

def Item: Type = +{ sku: Str, price: Int, stock: Int };
def Quote: Type = +{ subtotal: Int, shipping: Int, total: Int };

sub shipping($subtotal: Int): Int {
    return $subtotal >= 5000 ? 0 : 600;
}

sub quote($item: Item, $qty: Int): Quote {
    die "invalid quantity" if $qty < 1 || $qty > $item->{stock};
    my $subtotal = $item->{price} * $qty;
    my $fee = shipping($subtotal);
    return +{
        subtotal => $subtotal,
        shipping => $fee,
        total    => $subtotal + $fee,
    };
}

1;

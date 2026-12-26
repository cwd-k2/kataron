package Depot::Sales::Pricing;
use v5.40;
use Kataron;
use Depot::Model qw(Line Order);
use Depot::Index;

# Price per unit at reservation time. Partial returns use the same price.
sub unit[Pure]($price: Int, $discount: Int): Int {
    return $price - int($price * $discount / 100);
}

sub extended[Pure]($line: Line): Int {
    return $line->{price} * $line->{qty};
}

sub subtotal[Pure]($order: Order): Int {
    return Depot::Index::sum($order->{lines}, \&extended);
}

sub contribution[Pure]($line: Line): Int {
    my $remaining = $line->{qty} - $line->{returned};
    return $remaining * ($line->{price} - $line->{cost});
}

1;

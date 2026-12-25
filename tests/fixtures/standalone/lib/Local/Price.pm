package Local::Price;
use v5.40;

sub total {
    my ($price, $count) = @_;
    return $price * $count;
}

1;

package Example::Editor;
use v5.40;
use Kataron;

sub double_price[Pure]($price: Int): Int { $price * 2 }
my $item = +{ price => 21 };
my $cost = double_price($item->{price});
say $cost;

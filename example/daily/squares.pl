use Kataron;

sub square($n: Int): Int { $n * $n }

my @items: Array<Int> = (2, 3, 4);
my @squares: Array<Int> = map { square($_) } grep { $_ % 2 == 0 } @items;
say join(',', @squares);

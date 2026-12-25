use strict;
use warnings;

my @items = (2, 3, 4);
my @squares = map { $_ * $_ } grep { $_ % 2 == 0 } @items;
print join(',', @squares), "\n";

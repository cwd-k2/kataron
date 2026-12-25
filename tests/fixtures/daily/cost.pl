use Kataron;

sub cost($n: Int, $price: Int): Int { $n * $price }
my $total: Int = cost(2, 350);
print "$total\n";

package Example::Products;
use v5.40;
use Kataron;

# A static product occupies one argument slot. Division truncates toward zero.
def split_minutes($minutes: Int): (Int, Int) {
    ($minutes / 60, $minutes % 60)
}
def duration($parts: (Int, Int)): Type {
    my ($hours, $minutes) = $parts;
    my $total = $hours * 60 + $minutes;
    if ($total >= 60) { Str } else { Int }
}

my $short: duration(split_minutes(18)) = 18;
my $long: duration(split_minutes(95)) = '1h35';
say "$short / $long";

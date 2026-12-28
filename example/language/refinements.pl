package Example::Bounds;
use v5.40;
use Kataron;

def InRange($n: Int): Prop = 1 <= $n && $n <= 100;
def Percent = Int { InRange($_) };

sub clamp($x: Int, $lo: Int, $hi: Int): (Int { $lo <= $_ && $_ <= $hi })
    where $lo <= $hi
{
    return $lo if $x < $lo;
    return $hi if $x > $hi;
    return $x;
}

sub progress($n: Int): Percent {
    if (decide(InRange($n))) {
        my $checked: Percent = $n;
        return $checked;
    }
    return clamp($n, 1, 100);
}

say progress(35);
say progress(110);

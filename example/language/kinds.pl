package Example::Kinds;
use v5.40;
use Kataron;

# Restrict the type argument, while preserving its exact type.
def Numeric: Kind = Type { IsSubtype<$_, Num> };
sub first<T: Numeric>[Pure]($x: T, $y: T): T { $x }
my $count: Int = first(42, 0);
say $count;

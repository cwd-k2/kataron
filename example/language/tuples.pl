package Example::Tuples;
use v5.40;
use Kataron;

# List results and a single reference have different calling conventions.
sub label[Pure]($id: Int): Tuple<Int, Str> { return ($id, "job-$id") }
my ($number, $title) = label(42);
my $pair: TupleRef<Int, Str> = [$number, $title];
say join(' ', @$pair);

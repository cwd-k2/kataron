package Example::Dictionary;
use v5.40;
use Kataron;

# The dictionary is a value. Its method runs when Perl calls it.
def Show<T: Type> = +{ display: [Pure](T) -> Str };
impl Show<Int> = +{
    display => sub[Pure]($x: Int): Str { "n=$x" },
};

my $printer = resolve<Show<Int>>();
say $printer->{display}->(42);

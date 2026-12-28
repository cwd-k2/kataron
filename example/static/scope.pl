package Example::Scope;
use v5.40;
use Kataron;

def Item = Int;
sub remember<T: Type>($value: T): T {
    # Item shadows the package alias and keeps this invocation's T.
    def Item = T;
    def Pair<U: Type> = +{ label: U, item: Item };
    my $row: Pair<Str> = +{ label => 'sample', item => $value };
    return $row->{item};
}

my $word: Str = remember('blue');
my $number: Item = remember(21);
say "$word $number";

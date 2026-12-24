use v5.40;
use Kataron;

def Row: Type = +{ id: Int, name?: Str };
def Table: Type = ArrayRef<Row>;

sub rows[Pure](): Table {
    [+{ id => 1 }, +{ id => 2, name => 'Lin' }]
}

sub apply<A: Type, B: Type, E: Effect>[E]($x: A, $f: [E](A) -> B): B {
    $f->($x)
}

my $table: Table = rows();
my $scores: HashRef<ArrayRef<Num>> = +{ a => [1, 2] };
my $increment: [Pure](Int) -> Int = sub[Pure]($x: Int): Int { $x + 1 };
my $n: Int = apply(2, $increment);
say $n;

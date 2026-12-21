use v5.40;
use Typist -runtime;

BEGIN {
    type Row   => '{id: Int, name?: Str}';
    type Table => '[Row]';
}

sub rows :T(-> Table) () {
    [{id => 1}, {id => 2, name => 'Lin'}]
}

sub apply :T(<A, B> A, (A -> B) -> B) ($x, $f) {
    $f->($x)
}

my $table :T(Table) = rows();
my $scores :T({[Num]}) = {a => [1, 2]};
my $increment :T((Int -> Int)) = sub ($x) { $x + 1 };
my $n :T(Int) = apply(2, sub ($x) { $x + 1 });
say $n;

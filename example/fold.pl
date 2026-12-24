use Kataron;

data Tree<T: Type> = Leaf(T) | Branch(TupleRef<Tree<T>, Tree<T>>);

sub fold<T: Type, U: Type, E: Effect>[E](
    $tree: Tree<T>,
    $leaf: [E](T) -> U,
    $merge: [E](U, U) -> U
): U {
    match($tree,
        Leaf => sub ($x) { $leaf->($x) },
        Branch => sub ($pair) {
            $merge->(fold($pair->[0], $leaf, $merge),
                     fold($pair->[1], $leaf, $merge))
        },
    )
}

my $tree: Tree<Int> = Branch([Branch([Leaf(2), Leaf(3)]), Leaf(7)]);
sub plus($x: Int, $y: Int): Int { $x + $y }
sub times($x: Int, $y: Int): Int { $x * $y }

my $product: Int = fold($tree, sub ($x) { $x }, \&times);
my $sum: Int = fold($tree, sub ($x) { $x }, \&plus);
my $text: Str = fold($tree, sub ($n: Int): Str { "$n" },
    sub ($l: Str, $r: Str): Str { "$l:$r" });
say $product;
say $sum;
say $text;

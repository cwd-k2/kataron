use Kataron;

package Leaf {
    def __PACKAGE__<T: Type>: Type { value: T }
    sub value($self): T { $self->{value} }
}
sub Leaf<T: Type>($v: T): Leaf<T> { bless +{value => $v}, 'Leaf' }
package Branch {
    def __PACKAGE__<T: Type>: Type { value: TupleRef<Leaf<T> | Branch<T>, Leaf<T> | Branch<T>> }
    sub value($self): TupleRef<Leaf<T> | Branch<T>, Leaf<T> | Branch<T>> { $self->{value} }
}
sub Branch<T: Type>($v: TupleRef<Leaf<T> | Branch<T>, Leaf<T> | Branch<T>>): Branch<T> { bless +{value => $v}, 'Branch' }
def Tree<T: Type>: Type = Leaf<T> | Branch<T>;

sub fold<T: Type, U: Type, E: Effect>[E](
    $tree: Tree<T>,
    $leaf: [E](T) -> U,
    $merge: [E](U, U) -> U
): U {
    match($tree,
        Leaf => sub ($x) { $leaf->($x->value) },
        Branch => sub ($branch) {
            my $pair = $branch->value;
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

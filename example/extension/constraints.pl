use v5.40;
use Kataron;

def nested: Printable<ArrayRef<ArrayRef<Int>>> = auto_prove();
def variance: IsSubtype<[Pure](Num) -> Int, [Pure](Int) -> Num> = auto_prove();

sub twice<T: Type>[Pure]($x: T): Num where IsSubtype<T, Num> {
    $x + $x
}

sub display<T: Type>[Pure]($x: T): Str where Printable<T> {
    "value: $x"
}

sub label<T: Type>[Pure]($x: T): Str where Printable<T> {
    display($x)
}

say label(42);
say twice(21);

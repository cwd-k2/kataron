use v5.40;
use Kataron -check, -runtime;
use Local::Printable ();

BEGIN {
    prove 'Printable([[Int]])';
    prove '(Num -> Int) <: (Int -> Num)';
}

sub twice :T(a -> Num where a <: Num) ($x) {
    $x + $x
}

sub display :T(a -> Str where Printable(a)) ($x) {
    "value: $x"
}

sub label :T(a -> Str where Printable(a)) ($x) {
    display($x)
}

say label(42);
say twice(21);

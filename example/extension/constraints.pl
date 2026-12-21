use v5.40;
use Typist -check, -runtime;
use Local::Printable ();

BEGIN {
    prove 'Printable([[Int]])';
    prove '(Num -> Int) <: (Int -> Num)';
}

sub twice :T(<A> A -> Num where A <: Num) ($x) {
    $x + $x
}

sub display :T(<A> A -> Str where Printable(A)) ($x) {
    "value: $x"
}

sub label :T(<A> A -> Str where Printable(A)) ($x) {
    display($x)
}

say label(42);
say twice(21);

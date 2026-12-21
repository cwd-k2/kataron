package Local::Printable;
use v5.40;
use Typist::Rules qw(instance);

BEGIN {
    instance 'Printable(Int)';
    instance 'Printable(Str)';
    instance '<A> Printable([A]) where Printable(A)';
}
1;

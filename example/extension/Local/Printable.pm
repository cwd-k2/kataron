package Local::Printable;
use v5.40;
use Kataron::Rules qw(instance);

BEGIN {
    instance 'Printable(Int)';
    instance 'Printable(Str)';
    instance 'Printable([a]) where Printable(a)';
}
1;

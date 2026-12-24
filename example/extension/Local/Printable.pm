package Local::Printable;
use v5.40;
use Kataron::Rules qw(add_fact add_rule);

BEGIN {
    add_fact "print/$_", [Printable => $_] for qw(Int Str);
    my $item = [Printable => '?item'];
    my $items = [Printable => [array => '?item']];
    add_rule 'print/request', [want => $item], [want => $items];
    add_rule 'print/array', $items, [want => $items], $item;
}
1;

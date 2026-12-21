package Local::Reach;
use v5.40;
use Kataron::Rules qw(fact rule goal);

BEGIN {
    fact 'parse produces tree', [edge => 'source', 'tree'];
    fact 'resolve produces index', [edge => 'tree', 'index'];
    rule 'direct', [path => '?x', '?y'], [edge => '?x', '?y'];
    rule 'extend', [path => '?x', '?z'], [path => '?x', '?y'], [edge => '?y', '?z'];
}

UNITCHECK {
    goal [path => 'source', 'index'];
}
1;

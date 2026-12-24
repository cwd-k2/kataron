package Local::Reach;
use v5.40;
use Kataron::Rules qw(add_fact add_rule add_goal);

BEGIN {
    add_fact 'Parse', [edge => 'source', 'tree'];
    add_fact 'Resolve', [edge => 'tree', 'index'];
    add_rule 'Direct', [path => '?x', '?y'], [edge => '?x', '?y'];
    add_rule 'Extend', [path => '?x', '?z'], [path => '?x', '?y'], [edge => '?y', '?z'];
    add_goal [path => 'source', 'index'];
}
1;

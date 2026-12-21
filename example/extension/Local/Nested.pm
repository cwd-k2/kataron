package Local::Nested;
use v5.40;
use Kataron::Rules qw(add_fact add_rule add_goal);

# A demand limits recursive type construction to input shapes we actually need.
BEGIN {
    add_fact "scalar/$_", [scalar_type => $_] for qw(Int Str Num Bool);
    add_rule 'descend', [need => '?x'], [need => [array => '?x']];
    add_rule 'base', [leaf => '?x', '?x'], [scalar_type => '?x'];
    add_rule 'step', [leaf => [array => '?x'], '?y'],
        [need => [array => '?x']], [leaf => '?x', '?y'];
}

UNITCHECK {
    my $example = [array => [array => 'Int']];
    add_fact 'nested example', [need => $example];
    add_goal [leaf => $example, 'Int'];

    my $call = [call => 'Local::Nested::first_leaf'];
    add_rule 'recognize first_leaf', ['recognize'], $call;
    add_rule 'request shape', [need => '?shape'], $call, [type => 0, '?shape'];
    add_rule 'nullable leaf', [result => [maybe => '?t']],
        $call, [arity => 1], [type => 0, '?shape'], [leaf => '?shape', '?t'];
}

sub first_leaf ($tree) {
    while (ref($tree) eq 'ARRAY') { $tree = $tree->[0] }
    return $tree;
}
1;

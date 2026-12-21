package Local::Nested;
use v5.40;
use Kataron::Rules qw(fact rule goal);

# A demand limits recursive type construction to input shapes we actually need.
BEGIN {
    fact "scalar/$_", [scalar_type => $_] for qw(Int Str Num Bool);
    rule 'descend', [need => '?x'], [need => [array => '?x']];
    rule 'base', [leaf => '?x', '?x'], [scalar_type => '?x'];
    rule 'step', [leaf => [array => '?x'], '?y'],
        [need => [array => '?x']], [leaf => '?x', '?y'];
}

UNITCHECK {
    my $example = [array => [array => 'Int']];
    fact 'nested example', [need => $example];
    goal [leaf => $example, 'Int'];

    my $call = [call => 'Local::Nested::first_leaf'];
    rule 'recognize first_leaf', ['recognize'], $call;
    rule 'request shape', [need => '?shape'], $call, [type => 0, '?shape'];
    rule 'nullable leaf', [result => [maybe => '?t']],
        $call, [arity => 1], [type => 0, '?shape'], [leaf => '?shape', '?t'];
}

sub first_leaf ($tree) {
    while (ref($tree) eq 'ARRAY') { $tree = $tree->[0] }
    return $tree;
}
1;

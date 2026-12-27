package Kataron::Provider::Mouse;
use v5.40;
use Kataron::Provider::Attributes ();
use Kataron::Rules qw(add_rule add_fact);

UNITCHECK {
    add_fact 'object/framework/Mouse', [object_framework => 'Mouse'];
    for my $type (qw(Int Num Str)) {
        add_rule "object/mouse/$type", [object_constraint => 'Mouse', [str => $type], $type],
            [object_candidate => 'Mouse', [str => $type]];
    }
}
1;

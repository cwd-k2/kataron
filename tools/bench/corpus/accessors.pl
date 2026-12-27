use v5.40;
use Kataron::Provider::Attributes ();
use Kataron::Rules qw(add_rule write_rules);

# Reviewed assumptions for the two pinned applications. These declarations
# describe syntax only. No distribution is on the generator's include path.
UNITCHECK {
    Kataron::Provider::Attributes::attribute_helper('App::CSV', 'Moose', 'hasrw', 'rw', 'cmd_aliases');
    add_rule 'parsed-argv/instance', [result => [instance => 'MooseX::App::ParsedArgv']],
        [class_call => 'MooseX::App::ParsedArgv', 'instance', 0];
    add_rule 'parsed-argv/has', [object_attribute => 'MooseX::App::ParsedArgv', '?name', 'Moose'],
        [declaration => 'MooseX::App::ParsedArgv', 'has'], [use => 'Moose'], [arg => 0, [str => '?name']];
    for my $item (qw(Int Str)) {
        my $literal = [str => "ArrayRef[$item]"];
        add_rule "moose/array/$item", [object_constraint => 'Moose', $literal, [array => $item]],
            [object_candidate => 'Moose', $literal];
    }
}
write_rules($ARGV[0]);

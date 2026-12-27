package Kataron::Provider::TypeTiny;
use v5.40;
use Kataron::Rules qw(add_rule add_fact);

# A mapping is a project assumption about a named import, never a global
# equivalence between validators. Descend only into expressions in this site.
UNITCHECK {
    my $adapter = 'Kataron::Adapter::TypeTiny';
    add_rule 'tiny/moo', [tiny_want => '?expr'], [object_candidate => 'Moo', '?expr'];
    # The compatibility export and the dedicated adapter must both be
    # genuine imports. A local function named mouse_type proves nothing.
    for my $source ('Kataron::Adapter::Mouse', $adapter) {
        add_rule "tiny/bridge/$source", ['tiny_mouse_bridge'],
            [imported => $source, 'mouse_type'];
    }
    add_rule 'tiny/mouse', [tiny_want => '?expr'],
        [object_candidate => 'Mouse', [apply => 'mouse_type', '?expr']],
        ['tiny_mouse_bridge'];
    add_rule 'tiny/result/moo', [object_constraint => 'Moo', '?expr', '?type'],
        [object_candidate => 'Moo', '?expr'], [tiny_type => '?expr', '?type'];
    add_rule 'tiny/result/mouse', [object_constraint => 'Mouse', [apply => 'mouse_type', '?expr'], '?type'],
        [object_candidate => 'Mouse', [apply => 'mouse_type', '?expr']],
        ['tiny_mouse_bridge'], [tiny_type => '?expr', '?type'];

    for my $form (qw(bareword apply)) {
        my $expr = [$form => '?name'];
        add_rule "tiny/$form", [tiny_type => $expr, '?type'], [tiny_want => $expr],
            [imported => '?module', '?name'], [tiny_export => '?module', '?name', '?type'];
    }
    for my $type (qw(Int Num Str Bool Undef)) {
        my $expr = [apply => 'kataron_type', [str => $type]];
        add_rule "tiny/kataron/$type", [tiny_type => $expr, $type],
            [tiny_want => $expr], [imported => $adapter, 'kataron_type'];
    }
    for my ($name, $term) (qw(Maybe maybe ArrayRef array HashRef hash)) {
        add_fact "tiny/$name/prototype", [unary_import => "Types::Standard", $name];
        my $expr = [apply => $name, [array_literal => '?arg']];
        my @need = ([tiny_want => $expr], [imported => 'Types::Standard', $name]);
        add_rule "tiny/$name/inner", [tiny_want => '?arg'], @need;
        add_rule "tiny/$name/outer", [tiny_type => $expr, [$term => '?t']], @need,
            [tiny_type => '?arg', '?t'];
    }
}
1;

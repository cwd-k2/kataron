package Local::Objects;
use v5.40;
use Kataron::Provider::Moo ();
use Kataron::Provider::Mouse ();
use Kataron::Provider::TypeTiny ();
use Kataron::Rules qw(add_rule add_fact);

UNITCHECK {
    # These applications use canonical integer, numeric and text arguments.
    add_fact "standard/$_", [tiny_export => 'Types::Standard', $_, $_] for qw(Int Num Str Undef);
    for my ($module, $wrap) (qw(Moo moo_isa Mouse mouse_isa)) {
        my $validator = [apply => $wrap, [str => 'Port']];
        add_rule "network/$module", [object_constraint => $module, $validator, 'Port'],
            [object_candidate => $module, $validator], [use => 'NetworkTypes'];
    }
    add_rule 'order/quantity', [object_input => 'Moo', [apply => 'quantity_input'], 'Int', 'Int | Str'],
        [imported => 'Local::Quantity', 'quantity_input'];
}
1;

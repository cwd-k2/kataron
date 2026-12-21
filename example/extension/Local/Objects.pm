package Local::Objects;
use v5.40;
use Typist::Rules -adapter, qw(field_rule);

BEGIN {
    my %common = (
        constructor  => 'new',
        type_key     => 'isa',
        access_key   => 'is',
        read         => 'ro',
        write        => 'rw',
        required_key => 'required',
    );
    field_rule 'Moo', 'has', %common, wrapper => 'moo_isa';
    field_rule 'Mouse', 'has', %common, wrapper => 'mouse_isa',
        literals => { map { $_ => $_ } qw(Int Num Str) };
}
1;

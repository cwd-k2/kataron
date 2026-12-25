package Local::Catalog;
use v5.40;
use Exporter 'import';
our @EXPORT_OK = qw(product label);

sub product ($id) {
    return +{ id => $id, name => 'Lamp', stock => 3 };
}

sub label () { return (42, 'Lamp') }

1;

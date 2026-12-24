use v5.40;
use Local::Catalog qw(product label);
use Local::Price ();

my ($id, $name) = label();
my $item = product($id);
my $total = Local::Price::total(120, $item->{stock});

say '1..2';
say $item->{name} eq $name ? 'ok 1' : 'not ok 1';
say $total == 360 ? 'ok 2' : 'not ok 2';

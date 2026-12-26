package Depot::Input::Receiving;
use v5.40;
use Kataron;
use Depot::Model qw(State);
use Depot::Index;
use Depot::Input::Field;
use Depot::Supply::Receiving;

# Packing slips are keyed by supplier and receipt number. Never accept
# a shipment against another supplier's purchase order.
sub decode($row: Str): Str {
    die "invalid receiving row\n"
        unless $row =~ /\A([A-Za-z0-9]{1,12})\t([0-9]{1,12})\t([A-Za-z0-9_-]{1,40})\t([0-9]{1,7})\z/;
    my $supplier = $1;
    my $slip = $2;
    my $order = $3;
    my $count = Depot::Input::Field::number($4, 1, 1000000);
    return "slip-$supplier-$slip INBOUND $supplier $order $count";
}

sub accept($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 5);
    my $supplier = Depot::Input::Field::identifier($fields, 2);
    my $id = Depot::Input::Field::identifier($fields, 3);
    my $qty = Depot::Input::Field::qty($fields, 4);
    my $po = Depot::Index::fetch($s->{purchases}, $id);
    die "wrong supplier\n" unless $supplier eq $po->{supplier};
    return Depot::Supply::Receiving::accept($s, $id, $qty);
}

1;

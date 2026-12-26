package Depot::Command::Delivery;
use v5.40;
use Kataron;
use Depot::Model qw(State);
use Depot::Dispatch::Manifest;
use Depot::Dispatch::Packing;
use Depot::Dispatch::Refusal;
use Depot::Dispatch::Tracking;
use Depot::Input::Field;
use Depot::Sales::Return;

sub pack($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 3);
    my $order = Depot::Input::Field::identifier($fields, 2);
    return Depot::Dispatch::Packing::pack($s, $order);
}

sub unpack($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 3);
    my $order = Depot::Input::Field::identifier($fields, 2);
    return Depot::Dispatch::Packing::reopen($s, $order);
}

sub ship($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 5);
    my $order = Depot::Input::Field::identifier($fields, 2);
    my $carrier = Depot::Input::Field::identifier($fields, 3);
    my $tracking = Depot::Input::Field::identifier($fields, 4);
    return Depot::Dispatch::Manifest::ship($s, $order, $carrier, $tracking);
}

sub scan($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 5);
    my $carrier = Depot::Input::Field::identifier($fields, 2);
    my $tracking = Depot::Input::Field::identifier($fields, 3);
    my $event = Depot::Input::Field::identifier($fields, 4);
    return Depot::Dispatch::Tracking::scan($s, $carrier, $tracking, $event);
}

sub refuse($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 4);
    my $carrier = Depot::Input::Field::identifier($fields, 2);
    my $tracking = Depot::Input::Field::identifier($fields, 3);
    return Depot::Dispatch::Refusal::receive($s, $carrier, $tracking);
}

sub return($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 7);
    my $credit = Depot::Input::Field::identifier($fields, 2);
    my $order = Depot::Input::Field::identifier($fields, 3);
    my $sku = Depot::Input::Field::identifier($fields, 4);
    my $units = Depot::Input::Field::qty($fields, 5);
    my $condition = Depot::Input::Field::identifier($fields, 6);
    return Depot::Sales::Return::receive($s, $credit, $order, $sku, $units, $condition);
}

1;

package Depot::Command::Stock;
use v5.40;
use Kataron;
use Depot::Model qw(State);
use Depot::Input::Field;
use Depot::Stock::Catalog;
use Depot::Stock::Movement;
use Depot::Stock::Policy;
use Depot::Stock::Quarantine;

sub item($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 7);
    my $sku = Depot::Input::Field::identifier($fields, 2);
    my $price = Depot::Input::Field::price($fields, 3);
    my $cost = Depot::Input::Field::price($fields, 4);
    my $grams = Depot::Input::Field::weight($fields, 5);
    my $reorder = Depot::Input::Field::count($fields, 6);
    return Depot::Stock::Catalog::register($s, $sku, $price, $cost, $grams, $reorder);
}

sub price($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 5);
    my $sku = Depot::Input::Field::identifier($fields, 2);
    my $price = Depot::Input::Field::price($fields, 3);
    my $cost = Depot::Input::Field::price($fields, 4);
    return Depot::Stock::Policy::reprice($s, $sku, $price, $cost);
}

sub min($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 4);
    my $sku = Depot::Input::Field::identifier($fields, 2);
    my $reorder = Depot::Input::Field::count($fields, 3);
    return Depot::Stock::Policy::threshold($s, $sku, $reorder);
}

sub suspend($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 4);
    my $sku = Depot::Input::Field::identifier($fields, 2);
    my $flag = Depot::Input::Field::flag($fields, 3);
    return Depot::Stock::Policy::suspend($s, $sku, $flag);
}

sub count($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 4);
    my $sku = Depot::Input::Field::identifier($fields, 2);
    my $units = Depot::Input::Field::count($fields, 3);
    return Depot::Stock::Movement::adjust($s, $sku, $units);
}

sub damage($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 4);
    my $sku = Depot::Input::Field::identifier($fields, 2);
    my $units = Depot::Input::Field::qty($fields, 3);
    return Depot::Stock::Quarantine::damage($s, $sku, $units);
}

sub inspect($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 5);
    my $sku = Depot::Input::Field::identifier($fields, 2);
    my $units = Depot::Input::Field::qty($fields, 3);
    my $decision = Depot::Input::Field::identifier($fields, 4);
    return Depot::Stock::Quarantine::inspect($s, $sku, $units, $decision);
}

1;

package Depot::Command::Orders;
use v5.40;
use Kataron;
use Depot::Model qw(State Order);
use Depot::Input::Field;
use Depot::Order::Cancel;
use Depot::Order::Cart;
use Depot::Order::Confirm;
use Depot::Order::Draft;

sub order($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 4);
    my $order = Depot::Input::Field::identifier($fields, 2);
    my $customer = Depot::Input::Field::identifier($fields, 3);
    return Depot::Order::Draft::start($s, $order, $customer);
}

sub zone($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 4);
    my $order = Depot::Input::Field::identifier($fields, 2);
    my $zone = Depot::Input::Field::identifier($fields, 3);
    return Depot::Order::Draft::redirect($s, $order, $zone);
}

sub add($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 5);
    my $order = Depot::Input::Field::identifier($fields, 2);
    my $sku = Depot::Input::Field::identifier($fields, 3);
    my $units = Depot::Input::Field::qty($fields, 4);
    return Depot::Order::Cart::add($s, $order, $sku, $units);
}

sub resize($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 5);
    my $order = Depot::Input::Field::identifier($fields, 2);
    my $sku = Depot::Input::Field::identifier($fields, 3);
    my $units = Depot::Input::Field::count($fields, 4);
    return Depot::Order::Cart::resize($s, $order, $sku, $units);
}

sub confirm($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 3);
    my $order = Depot::Input::Field::identifier($fields, 2);
    return Depot::Order::Confirm::commit($s, $order);
}

sub cancel($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 3);
    my $order = Depot::Input::Field::identifier($fields, 2);
    return Depot::Order::Cancel::cancel($s, $order);
}

1;

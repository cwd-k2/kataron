package Depot::Command::Accounts;
use v5.40;
use Kataron;
use Depot::Model qw(State);
use Depot::Finance::Receivable;
use Depot::Input::Field;
use Depot::Sales::Account;

sub customer($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 6);
    my $customer = Depot::Input::Field::identifier($fields, 2);
    my $zone = Depot::Input::Field::identifier($fields, 3);
    my $discount = Depot::Input::Field::discount($fields, 4);
    my $limit = Depot::Input::Field::limit($fields, 5);
    return Depot::Sales::Account::register($s, $customer, $zone, $discount, $limit);
}

sub terms($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 5);
    my $customer = Depot::Input::Field::identifier($fields, 2);
    my $limit = Depot::Input::Field::limit($fields, 3);
    my $discount = Depot::Input::Field::discount($fields, 4);
    return Depot::Sales::Account::terms($s, $customer, $limit, $discount);
}

sub block($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 4);
    my $customer = Depot::Input::Field::identifier($fields, 2);
    my $flag = Depot::Input::Field::flag($fields, 3);
    return Depot::Sales::Account::block($s, $customer, $flag);
}

sub pay($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 4);
    my $order = Depot::Input::Field::identifier($fields, 2);
    my $amount = Depot::Input::Field::money($fields, 3);
    return Depot::Finance::Receivable::collect($s, $order, $amount);
}

sub refund($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 4);
    my $order = Depot::Input::Field::identifier($fields, 2);
    my $amount = Depot::Input::Field::money($fields, 3);
    return Depot::Finance::Receivable::refund($s, $order, $amount);
}

1;

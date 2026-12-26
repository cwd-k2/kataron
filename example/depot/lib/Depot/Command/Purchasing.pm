package Depot::Command::Purchasing;
use v5.40;
use Kataron;
use Depot::Model qw(State Purchase);
use Depot::Finance::Payable;
use Depot::Input::Field;
use Depot::Supply::Purchase;
use Depot::Supply::Receiving;
use Depot::Supply::Vendor;

sub vendor($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 4);
    my $vendor = Depot::Input::Field::identifier($fields, 2);
    my $days = Depot::Input::Field::days($fields, 3);
    return Depot::Supply::Vendor::onboard($s, $vendor, $days);
}

sub hold($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 4);
    my $vendor = Depot::Input::Field::identifier($fields, 2);
    my $flag = Depot::Input::Field::flag($fields, 3);
    return Depot::Supply::Vendor::hold($s, $vendor, $flag);
}

sub buy($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 7);
    my $purchase = Depot::Input::Field::identifier($fields, 2);
    my $vendor = Depot::Input::Field::identifier($fields, 3);
    my $sku = Depot::Input::Field::identifier($fields, 4);
    my $units = Depot::Input::Field::qty($fields, 5);
    my $cost = Depot::Input::Field::price($fields, 6);
    return Depot::Supply::Purchase::place($s, $purchase, $vendor, $sku, $units, $cost);
}

sub receive($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 4);
    my $purchase = Depot::Input::Field::identifier($fields, 2);
    my $units = Depot::Input::Field::qty($fields, 3);
    return Depot::Supply::Receiving::accept($s, $purchase, $units);
}

sub short($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 3);
    my $purchase = Depot::Input::Field::identifier($fields, 2);
    return Depot::Supply::Receiving::close_short($s, $purchase);
}

sub remit($s: State, $fields: ArrayRef<Str>): Str {
    Depot::Input::Field::arity($fields, 4);
    my $purchase = Depot::Input::Field::identifier($fields, 2);
    my $amount = Depot::Input::Field::money($fields, 3);
    return Depot::Finance::Payable::remit($s, $purchase, $amount);
}

1;

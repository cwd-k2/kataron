package Depot::Command;
use v5.40;
use Kataron;
use Depot::Model qw(State);
use Depot::Command::Accounts;
use Depot::Command::Delivery;
use Depot::Command::Orders;
use Depot::Command::Purchasing;
use Depot::Command::Stock;
use Depot::Input::Command;
use Depot::Input::Receiving;

sub execute($s: State, $fields: ArrayRef<Str>): Str {
    my $verb = Depot::Input::Command::verb($fields);
    return Depot::Input::Receiving::accept($s, $fields) if $verb eq 'INBOUND';
    return Depot::Command::Stock::item($s, $fields) if $verb eq 'ITEM';
    return Depot::Command::Stock::price($s, $fields) if $verb eq 'PRICE';
    return Depot::Command::Stock::min($s, $fields) if $verb eq 'MIN';
    return Depot::Command::Stock::suspend($s, $fields) if $verb eq 'SUSPEND';
    return Depot::Command::Stock::count($s, $fields) if $verb eq 'COUNT';
    return Depot::Command::Stock::damage($s, $fields) if $verb eq 'DAMAGE';
    return Depot::Command::Stock::inspect($s, $fields) if $verb eq 'INSPECT';
    return Depot::Command::Purchasing::vendor($s, $fields) if $verb eq 'VENDOR';
    return Depot::Command::Purchasing::hold($s, $fields) if $verb eq 'HOLD';
    return Depot::Command::Purchasing::buy($s, $fields) if $verb eq 'BUY';
    return Depot::Command::Purchasing::receive($s, $fields) if $verb eq 'RECEIVE';
    return Depot::Command::Purchasing::short($s, $fields) if $verb eq 'SHORT';
    return Depot::Command::Purchasing::remit($s, $fields) if $verb eq 'REMIT';
    return Depot::Command::Accounts::customer($s, $fields) if $verb eq 'CUSTOMER';
    return Depot::Command::Accounts::terms($s, $fields) if $verb eq 'TERMS';
    return Depot::Command::Accounts::block($s, $fields) if $verb eq 'BLOCK';
    return Depot::Command::Accounts::pay($s, $fields) if $verb eq 'PAY';
    return Depot::Command::Accounts::refund($s, $fields) if $verb eq 'REFUND';
    return Depot::Command::Orders::order($s, $fields) if $verb eq 'ORDER';
    return Depot::Command::Orders::zone($s, $fields) if $verb eq 'ZONE';
    return Depot::Command::Orders::add($s, $fields) if $verb eq 'ADD';
    return Depot::Command::Orders::resize($s, $fields) if $verb eq 'RESIZE';
    return Depot::Command::Orders::confirm($s, $fields) if $verb eq 'CONFIRM';
    return Depot::Command::Orders::cancel($s, $fields) if $verb eq 'CANCEL';
    return Depot::Command::Delivery::pack($s, $fields) if $verb eq 'PACK';
    return Depot::Command::Delivery::unpack($s, $fields) if $verb eq 'UNPACK';
    return Depot::Command::Delivery::ship($s, $fields) if $verb eq 'SHIP';
    return Depot::Command::Delivery::scan($s, $fields) if $verb eq 'SCAN';
    return Depot::Command::Delivery::refuse($s, $fields) if $verb eq 'REFUSE';
    return Depot::Command::Delivery::return($s, $fields) if $verb eq 'RETURN';
    die "unknown operation: $verb\n";
}

1;
